package ink.kalem

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import java.io.File
import java.io.FileOutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.InvalidKeyException
import java.security.KeyStore
import java.security.MessageDigest
import java.security.UnrecoverableEntryException
import java.util.UUID
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

object KalemKeystore {
    private const val ANDROID_KEYSTORE = "AndroidKeyStore"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
    private const val GCM_TAG_BITS = 128
    private const val FORMAT_VERSION: Byte = 1
    private val MAGIC = byteArrayOf('K'.code.toByte(), 'L'.code.toByte(), 'K'.code.toByte(), 'S'.code.toByte())
    private val lock = Any()

    @JvmStatic
    fun get(context: Context, service: String, user: String): String = synchronized(lock) {
        try {
            val file = entryFile(context, service, user)
            if (!file.exists()) {
                return "N"
            }
            val raw = file.readBytes()
            val headerLen = MAGIC.size + 2
            if (raw.size < headerLen) {
                return "E:corrupt_entry"
            }
            for (i in MAGIC.indices) {
                if (raw[i] != MAGIC[i]) {
                    return "E:corrupt_entry"
                }
            }
            if (raw[MAGIC.size] != FORMAT_VERSION) {
                return "E:corrupt_entry"
            }
            val ivLen = raw[MAGIC.size + 1].toInt() and 0xFF
            if (ivLen < 12 || ivLen > 32 || raw.size < headerLen + ivLen + (GCM_TAG_BITS / 8)) {
                return "E:corrupt_entry"
            }
            val iv = raw.copyOfRange(headerLen, headerLen + ivLen)
            val ciphertext = raw.copyOfRange(headerLen + ivLen, raw.size)
            val alias = serviceAlias(service)
            val dir = serviceDir(context, service)
            val key = loadExistingKey(alias)
            if (key == null) {
                purgeEncryptedEntries(dir)
                return "N"
            }
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(GCM_TAG_BITS, iv))
            cipher.updateAAD(aadBytes(service, user))
            val plaintext = cipher.doFinal(ciphertext)
            "V:" + String(plaintext, Charsets.UTF_8)
        } catch (_: KeyPermanentlyInvalidatedException) {
            "E:key_invalidated"
        } catch (_: UnrecoverableEntryException) {
            "E:key_invalidated"
        } catch (_: InvalidKeyException) {
            "E:key_invalidated"
        } catch (_: AEADBadTagException) {
            "E:cipher_failed"
        } catch (_: java.io.IOException) {
            "E:io_failed"
        } catch (_: Throwable) {
            "E:keystore_unavailable"
        }
    }

    @JvmStatic
    fun set(context: Context, service: String, user: String, secret: String): String = synchronized(lock) {
        try {
            val alias = serviceAlias(service)
            val dir = serviceDir(context, service)
            if (!dir.exists() && !dir.mkdirs() && !dir.exists()) {
                return "E:io_failed"
            }
            val plaintext = secret.toByteArray(Charsets.UTF_8)
            val aad = aadBytes(service, user)
            val (iv, ciphertext) = encryptWithRecovery(alias, dir, plaintext, aad)
            if (iv.size < 12 || iv.size > 32) {
                return "E:cipher_failed"
            }
            val payload = ByteArray(MAGIC.size + 2 + iv.size + ciphertext.size)
            MAGIC.copyInto(payload, 0)
            payload[MAGIC.size] = FORMAT_VERSION
            payload[MAGIC.size + 1] = iv.size.toByte()
            iv.copyInto(payload, MAGIC.size + 2)
            ciphertext.copyInto(payload, MAGIC.size + 2 + iv.size)
            writeAtomic(entryFile(context, service, user), payload)
            "OK"
        } catch (_: java.io.IOException) {
            "E:io_failed"
        } catch (_: Throwable) {
            "E:keystore_unavailable"
        }
    }

    @JvmStatic
    fun delete(context: Context, service: String, user: String): String = synchronized(lock) {
        try {
            val file = entryFile(context, service, user)
            if (!file.exists()) {
                return "OK"
            }
            if (file.delete() || !file.exists()) "OK" else "E:io_failed"
        } catch (_: Throwable) {
            "E:io_failed"
        }
    }

    private fun encryptWithRecovery(
        alias: String,
        dir: File,
        plaintext: ByteArray,
        aad: ByteArray
    ): Pair<ByteArray, ByteArray> {
        return try {
            val key = getOrCreateKey(alias, dir)
            seal(key, plaintext, aad)
        } catch (_: KeyPermanentlyInvalidatedException) {
            resetServiceKey(alias, dir)
            seal(generateKey(alias), plaintext, aad)
        } catch (_: UnrecoverableEntryException) {
            resetServiceKey(alias, dir)
            seal(generateKey(alias), plaintext, aad)
        } catch (_: InvalidKeyException) {
            resetServiceKey(alias, dir)
            seal(generateKey(alias), plaintext, aad)
        }
    }

    private fun seal(key: SecretKey, plaintext: ByteArray, aad: ByteArray): Pair<ByteArray, ByteArray> {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        cipher.updateAAD(aad)
        val ciphertext = cipher.doFinal(plaintext)
        return Pair(cipher.iv, ciphertext)
    }

    private fun loadExistingKey(alias: String): SecretKey? {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        return ks.getKey(alias, null) as? SecretKey
    }

    private fun getOrCreateKey(alias: String, dir: File): SecretKey {
        val existing = loadExistingKey(alias)
        if (existing != null) {
            return existing
        }
        purgeEncryptedEntries(dir)
        return generateKey(alias)
    }

    private fun generateKey(alias: String): SecretKey {
        val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setRandomizedEncryptionRequired(true)
            .setUserAuthenticationRequired(false)
            .build()
        keyGen.init(spec)
        return keyGen.generateKey()
    }

    private fun resetServiceKey(alias: String, dir: File) {
        try {
            val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
            if (ks.containsAlias(alias)) {
                ks.deleteEntry(alias)
            }
        } catch (_: Throwable) {
        }
        purgeEncryptedEntries(dir)
    }

    private fun purgeEncryptedEntries(dir: File) {
        dir.listFiles()?.forEach { child ->
            if (child.isFile && child.name.endsWith(".enc")) {
                child.delete()
            }
        }
    }

    private fun writeAtomic(target: File, bytes: ByteArray) {
        val parent = target.parentFile ?: throw java.io.IOException("missing parent directory")
        val tmp = File(parent, "${target.name}.tmp.${UUID.randomUUID()}")
        try {
            FileOutputStream(tmp).use { out ->
                out.write(bytes)
                out.flush()
                out.fd.sync()
            }
            try {
                Files.move(
                    tmp.toPath(),
                    target.toPath(),
                    StandardCopyOption.REPLACE_EXISTING,
                    StandardCopyOption.ATOMIC_MOVE
                )
            } catch (_: Throwable) {
                Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
            }
        } finally {
            if (tmp.exists()) {
                tmp.delete()
            }
        }
    }

    private fun serviceAlias(service: String): String =
        "kalem.keystore.v1." + sha256Hex(service).substring(0, 32)

    private fun serviceDir(context: Context, service: String): File =
        File(File(context.filesDir, "kalem-keystore"), sha256Hex(service).substring(0, 32))

    private fun entryFile(context: Context, service: String, user: String): File =
        File(serviceDir(context, service), sha256Hex("$service\u0000$user") + ".enc")

    private fun aadBytes(service: String, user: String): ByteArray =
        "kalem-keystore-v1\u0000$service\u0000$user".toByteArray(Charsets.UTF_8)

    private fun sha256Hex(input: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(input.toByteArray(Charsets.UTF_8))
        val out = StringBuilder(digest.size * 2)
        for (b in digest) {
            val v = b.toInt() and 0xFF
            out.append(HEX[v ushr 4])
            out.append(HEX[v and 0x0F])
        }
        return out.toString()
    }

    private const val HEX = "0123456789abcdef"
}
