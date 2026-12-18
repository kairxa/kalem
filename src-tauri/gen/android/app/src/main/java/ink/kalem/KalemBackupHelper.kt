package ink.kalem

import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.util.Locale
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

internal object KalemBackupHelper {
    const val MAX_URI_LEN = 4096
    const val STAGING_DIR_NAME = ".kalem-backup-staging"
    private const val CHUNK_SIZE = 65_536

    fun resolveStagingChild(dataDir: File, rawPath: String): File? {
        if (rawPath.isBlank()) {
            return null
        }
        return try {
            val root = File(dataDir, STAGING_DIR_NAME).canonicalFile
            val target = File(rawPath).canonicalFile
            if (!target.path.startsWith(root.path + File.separator)) {
                null
            } else {
                target
            }
        } catch (_: Throwable) {
            null
        }
    }

    fun validateBackupUriParts(
        uriString: String?,
        scheme: String?,
        encodedAuthority: String?,
        userInfo: String?,
        host: String?,
        port: Int,
        encodedPath: String?,
        packageName: String,
        providerPackage: String?,
    ): Boolean {
        if (uriString.isNullOrEmpty() || uriString.length > MAX_URI_LEN) {
            return false
        }
        if (uriString.any { it.isWhitespace() || it.isISOControl() }) {
            return false
        }
        if (scheme == null || !scheme.equals("content", ignoreCase = true)) {
            return false
        }
        if (userInfo != null || port != -1) {
            return false
        }
        if (host.isNullOrEmpty() || encodedAuthority.isNullOrEmpty()) {
            return false
        }
        if (encodedAuthority != host) {
            return false
        }
        if (encodedAuthority.any { it == '@' || it == ':' || it == '%' || it == '\\' }) {
            return false
        }
        if (encodedPath.isNullOrBlank() || encodedPath == "/") {
            return false
        }
        val pkg = packageName.lowercase(Locale.ROOT)
        val loweredHost = host.lowercase(Locale.ROOT)
        if (loweredHost == pkg || loweredHost.startsWith("$pkg.")) {
            return false
        }
        if (providerPackage != null && providerPackage.equals(packageName, ignoreCase = true)) {
            return false
        }
        return true
    }

    fun copyBoundedStream(input: InputStream, destFile: File, maxBytes: Long): String {
        if (maxBytes <= 0L) {
            return "E:invalid_limit"
        }
        if (!destFile.createNewFile()) {
            return "E:io"
        }
        var total = 0L
        val buf = ByteArray(CHUNK_SIZE)
        try {
            FileOutputStream(destFile).use { out ->
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    total += n.toLong()
                    if (total > maxBytes) {
                        out.close()
                        destFile.delete()
                        return "E:too_large"
                    }
                    if (n > 0) {
                        out.write(buf, 0, n)
                    }
                }
                out.flush()
            }
            return "OK"
        } catch (_: Throwable) {
            destFile.delete()
            return "E:io"
        }
    }
}

internal class BackupPickerCoordinator<T>(private val timeoutMs: Long = 15 * 60 * 1000L) {
    sealed class Outcome<out T> {
        data class Selected<T>(val value: T) : Outcome<T>()
        data object Cancelled : Outcome<Nothing>()
        data class Failed(val code: String) : Outcome<Nothing>()
    }

    private class Pending<T>(
        val id: String,
        val future: CompletableFuture<Outcome<T>>,
        var cleanup: (() -> Unit)? = null,
    )

    private val lock = Any()
    private var active: Pending<T>? = null

    fun launch(start: (requestId: String, fail: (String) -> Unit) -> Unit): Outcome<T> {
        val requestId = UUID.randomUUID().toString()
        val future = CompletableFuture<Outcome<T>>()
        synchronized(lock) {
            if (active != null) {
                return Outcome.Failed("busy")
            }
            active = Pending(requestId, future)
        }
        val fail: (String) -> Unit = { code -> failById(requestId, code) }
        try {
            start(requestId, fail)
        } catch (_: Throwable) {
            fail("picker_failed")
        }
        return try {
            future.get(timeoutMs, TimeUnit.MILLISECONDS)
        } catch (_: Throwable) {
            val cleanup = synchronized(lock) {
                val cur = active
                if (cur != null && cur.id == requestId) {
                    active = null
                    cur.cleanup
                } else {
                    null
                }
            }
            runCleanup(cleanup)
            Outcome.Failed("picker_failed")
        }
    }

    fun attachCleanup(requestId: String, cleanup: () -> Unit): Boolean {
        val attached = synchronized(lock) {
            val cur = active
            if (cur != null && cur.id == requestId) {
                cur.cleanup = cleanup
                true
            } else {
                false
            }
        }
        if (!attached) {
            runCleanup(cleanup)
        }
        return attached
    }

    private fun failById(requestId: String, code: String) {
        val pair = synchronized(lock) {
            val cur = active
            if (cur != null && cur.id == requestId) {
                active = null
                Pair(cur.future, cur.cleanup)
            } else {
                null
            }
        }
        if (pair != null) {
            runCleanup(pair.second)
            pair.first.complete(Outcome.Failed(code))
        }
    }

    fun onResult(requestId: String, resultCode: Int, okCode: Int, canceledCode: Int, value: T?) {
        val pair = synchronized(lock) {
            val cur = active
            if (cur != null && cur.id == requestId) {
                active = null
                Pair(cur.future, cur.cleanup)
            } else {
                null
            }
        } ?: return
        runCleanup(pair.second)
        val outcome = when {
            resultCode == canceledCode -> Outcome.Cancelled
            resultCode == okCode && value != null -> Outcome.Selected(value)
            else -> Outcome.Failed("picker_failed")
        }
        pair.first.complete(outcome)
    }

    fun onActivityDestroyed() {
        val pair = synchronized(lock) {
            val cur = active
            active = null
            cur?.let { Pair(it.future, it.cleanup) }
        }
        if (pair != null) {
            runCleanup(pair.second)
            pair.first.complete(Outcome.Failed("activity_destroyed"))
        }
    }

    private fun runCleanup(cleanup: (() -> Unit)?) {
        if (cleanup != null) {
            try {
                cleanup()
            } catch (_: Throwable) {
            }
        }
    }
}
