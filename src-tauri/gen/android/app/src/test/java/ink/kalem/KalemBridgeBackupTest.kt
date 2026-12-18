package ink.kalem

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.nio.file.Files
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class KalemBridgeBackupTest {
    @get:Rule
    val tmp = TemporaryFolder()

    @Test
    fun resolveStagingChild_acceptsDataDirStagingAndRejectsEscapes() {
        val dataDir = tmp.newFolder("dataDir")
        val staging = File(dataDir, KalemBackupHelper.STAGING_DIR_NAME).apply { mkdirs() }
        val valid = File(staging, "export-1.zip")
        assertNotNull(KalemBackupHelper.resolveStagingChild(dataDir, valid.path))

        val filesStaging = File(File(dataDir, "files"), KalemBackupHelper.STAGING_DIR_NAME).apply { mkdirs() }
        val wrongFilesChild = File(filesStaging, "export-1.zip")
        assertNull(KalemBackupHelper.resolveStagingChild(dataDir, wrongFilesChild.path))

        val traversal = File(staging, "../outside.zip")
        assertNull(KalemBackupHelper.resolveStagingChild(dataDir, traversal.path))

        val prefixCollisionDir = File(dataDir, "${KalemBackupHelper.STAGING_DIR_NAME}-evil").apply { mkdirs() }
        val prefixCollisionFile = File(prefixCollisionDir, "export-1.zip")
        assertNull(KalemBackupHelper.resolveStagingChild(dataDir, prefixCollisionFile.path))

        val outside = File(tmp.root, "secret.zip").apply { writeText("secret") }
        val symlink = File(staging, "link.zip")
        Files.createSymbolicLink(symlink.toPath(), outside.toPath())
        assertNull(KalemBackupHelper.resolveStagingChild(dataDir, symlink.path))
    }

    @Test
    fun validateBackupUriParts_acceptsExternalContentUri() {
        assertTrue(
            KalemBackupHelper.validateBackupUriParts(
                uriString = "content://com.android.externalstorage.documents/document/primary%3ABook.zip",
                scheme = "content",
                encodedAuthority = "com.android.externalstorage.documents",
                userInfo = null,
                host = "com.android.externalstorage.documents",
                port = -1,
                encodedPath = "/document/primary%3ABook.zip",
                packageName = "ink.kalem",
                providerPackage = "com.android.externalstorage",
            ),
        )
    }

    @Test
    fun validateBackupUriParts_rejectsSelfOwnedEncodedBlankPathAndMalformedUris() {
        val pkg = "ink.kalem"
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "file:///data/user/0/ink.kalem/files/secret",
                "file",
                "",
                null,
                "",
                -1,
                "/data/user/0/ink.kalem/files/secret",
                pkg,
                null,
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://0@ink.kalem.fileprovider/cache/a.zip",
                "content",
                "0@ink.kalem.fileprovider",
                "0",
                "ink.kalem.fileprovider",
                -1,
                "/cache/a.zip",
                pkg,
                pkg,
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://0%40ink.kalem.fileprovider/cache/a.zip",
                "content",
                "0%40ink.kalem.fileprovider",
                null,
                "0@ink.kalem.fileprovider",
                -1,
                "/cache/a.zip",
                pkg,
                null,
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://INK.KALEM.FILEPROVIDER/cache/a.zip",
                "content",
                "INK.KALEM.FILEPROVIDER",
                null,
                "INK.KALEM.FILEPROVIDER",
                -1,
                "/cache/a.zip",
                pkg,
                null,
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://ink.kalem.debug.fileprovider/cache/a.zip",
                "content",
                "ink.kalem.debug.fileprovider",
                null,
                "ink.kalem.debug.fileprovider",
                -1,
                "/cache/a.zip",
                "ink.kalem.debug",
                null,
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://other.provider:8080/doc",
                "content",
                "other.provider:8080",
                null,
                "other.provider",
                8080,
                "/doc",
                pkg,
                "other.pkg",
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://other.provider/doc with space",
                "content",
                "other.provider",
                null,
                "other.provider",
                -1,
                "/doc with space",
                pkg,
                "other.pkg",
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://other.provider/" + "a".repeat(KalemBackupHelper.MAX_URI_LEN),
                "content",
                "other.provider",
                null,
                "other.provider",
                -1,
                "/" + "a".repeat(KalemBackupHelper.MAX_URI_LEN),
                pkg,
                "other.pkg",
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://custom.alias.provider/doc",
                "content",
                "custom.alias.provider",
                null,
                "custom.alias.provider",
                -1,
                "/doc",
                pkg,
                pkg,
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://other.provider",
                "content",
                "other.provider",
                null,
                "other.provider",
                -1,
                null,
                pkg,
                "other.pkg",
            ),
        )
        assertFalse(
            KalemBackupHelper.validateBackupUriParts(
                "content://other.provider/",
                "content",
                "other.provider",
                null,
                "other.provider",
                -1,
                "/",
                pkg,
                "other.pkg",
            ),
        )
    }

    @Test
    fun backupPickerCoordinator_handlesLifecycleRecreationAsyncFailuresAndTimeouts() {
        val ok = -1
        val cancel = 0
        val coord = BackupPickerCoordinator<String>(timeoutMs = 2000L)

        val selected = coord.launch { id, _ -> coord.onResult(id, ok, ok, cancel, "uri-1") }
        assertEquals(BackupPickerCoordinator.Outcome.Selected("uri-1"), selected)

        val cancelled = coord.launch { id, _ -> coord.onResult(id, cancel, ok, cancel, null) }
        assertEquals(BackupPickerCoordinator.Outcome.Cancelled, cancelled)

        val nullData = coord.launch { id, _ -> coord.onResult(id, ok, ok, cancel, null) }
        assertEquals(BackupPickerCoordinator.Outcome.Failed("picker_failed"), nullData)

        val launchErr = coord.launch { _, _ -> throw IllegalStateException("no handler") }
        assertEquals(BackupPickerCoordinator.Outcome.Failed("picker_failed"), launchErr)

        val uiExec = Executors.newSingleThreadExecutor()
        try {
            val asyncLaunchErr = coord.launch { _, fail ->
                uiExec.submit {
                    try {
                        throw IllegalStateException("deferred UI failure")
                    } catch (_: Throwable) {
                        fail("picker_failed")
                    }
                }
            }
            assertEquals(BackupPickerCoordinator.Outcome.Failed("picker_failed"), asyncLaunchErr)

            val asyncDestroyed = coord.launch { _, fail ->
                uiExec.submit { fail("activity_destroyed") }
            }
            assertEquals(BackupPickerCoordinator.Outcome.Failed("activity_destroyed"), asyncDestroyed)
        } finally {
            uiExec.shutdownNow()
        }

        var destroyedReqId = ""
        var cleanedUp = false
        val destroyed = coord.launch { id, _ ->
            destroyedReqId = id
            coord.attachCleanup(id) { cleanedUp = true }
            coord.onActivityDestroyed()
        }
        assertEquals(BackupPickerCoordinator.Outcome.Failed("activity_destroyed"), destroyed)
        assertTrue(cleanedUp)

        val recreated = coord.launch { freshId, _ ->
            coord.onResult(destroyedReqId, ok, ok, cancel, "stale-pre-recreation-uri")
            coord.onResult(freshId, ok, ok, cancel, "fresh-post-recreation-uri")
        }
        assertEquals(BackupPickerCoordinator.Outcome.Selected("fresh-post-recreation-uri"), recreated)

        val exec = Executors.newSingleThreadExecutor()
        val started = CountDownLatch(1)
        var activeId = ""
        try {
            val first = exec.submit<BackupPickerCoordinator.Outcome<String>> {
                coord.launch { id, _ ->
                    activeId = id
                    started.countDown()
                }
            }
            assertTrue(started.await(1, TimeUnit.SECONDS))
            val second = coord.launch { _, _ -> }
            assertEquals(BackupPickerCoordinator.Outcome.Failed("busy"), second)
            coord.onResult(activeId, cancel, ok, cancel, null)
            assertEquals(BackupPickerCoordinator.Outcome.Cancelled, first.get(2, TimeUnit.SECONDS))
        } finally {
            exec.shutdownNow()
        }

        val shortCoord = BackupPickerCoordinator<String>(timeoutMs = 40L)
        var timedOutId = ""
        var lateFail: ((String) -> Unit)? = null
        val timedOut = shortCoord.launch { id, fail ->
            timedOutId = id
            lateFail = fail
        }
        assertEquals(BackupPickerCoordinator.Outcome.Failed("picker_failed"), timedOut)
        lateFail?.invoke("picker_failed")
        val afterTimeoutAndLateFail = shortCoord.launch { freshId, _ ->
            shortCoord.onResult(timedOutId, ok, ok, cancel, "stale-uri-1")
            shortCoord.onResult(freshId, ok, ok, cancel, "fresh-uri-2")
        }
        assertEquals(BackupPickerCoordinator.Outcome.Selected("fresh-uri-2"), afterTimeoutAndLateFail)
    }

    @Test
    fun copyBoundedStream_enforcesCapAndCleansUpOnOverflowOrError() {
        val exactDest = File(tmp.root, "exact.zip")
        val exactRes = KalemBackupHelper.copyBoundedStream(
            ByteArrayInputStream(ByteArray(128) { 7 }),
            exactDest,
            128L,
        )
        assertEquals("OK", exactRes)
        assertEquals(128L, exactDest.length())

        val overDest = File(tmp.root, "over.zip")
        val overRes = KalemBackupHelper.copyBoundedStream(
            ByteArrayInputStream(ByteArray(129) { 7 }),
            overDest,
            128L,
        )
        assertEquals("E:too_large", overRes)
        assertFalse(overDest.exists())

        val errDest = File(tmp.root, "err.zip")
        val failingStream = object : InputStream() {
            override fun read(): Int = throw IOException("boom")
            override fun read(b: ByteArray, off: Int, len: Int): Int = throw IOException("boom")
        }
        val errRes = KalemBackupHelper.copyBoundedStream(failingStream, errDest, 128L)
        assertEquals("E:io", errRes)
        assertFalse(errDest.exists())
    }
}
