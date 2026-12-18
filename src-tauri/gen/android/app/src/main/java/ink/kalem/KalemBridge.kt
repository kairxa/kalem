package ink.kalem

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import java.io.File
import java.io.FileInputStream
import java.lang.ref.WeakReference
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

object KalemBridge {
    private const val MAX_URL_LEN = 2048
    private const val MAX_SHARE_BYTES = 67_108_864L
    private val SAVE_TOKEN_TTL_NS = TimeUnit.MINUTES.toNanos(5)
    private const val MAX_SAVE_TOKENS = 4
    private const val COPY_CHUNK_SIZE = 65_536
    private val networkRegistered = AtomicBoolean(false)
    private val secureRandom = SecureRandom()

    private data class PendingGrant(val uri: Uri, val createdAtNs: Long)

    @Volatile
    private var activityRef: WeakReference<ComponentActivity>? = null

    private val savePicker = BackupPickerCoordinator<Uri>()
    private val openPicker = BackupPickerCoordinator<Uri>()
    private val saveGrants = ConcurrentHashMap<String, PendingGrant>()

    internal fun attachBackupActivity(activity: ComponentActivity) {
        activityRef = WeakReference(activity)
    }

    internal fun detachBackupActivity(activity: ComponentActivity) {
        if (activityRef?.get() === activity) {
            activityRef = null
            savePicker.onActivityDestroyed()
            openPicker.onActivityDestroyed()
        }
    }

    private fun launchRequestBoundPicker(
        activity: ComponentActivity,
        picker: BackupPickerCoordinator<Uri>,
        prefix: String,
        intent: Intent,
    ): BackupPickerCoordinator.Outcome<Uri> {
        return picker.launch { requestId, fail ->
            activity.runOnUiThread {
                if (activity.isFinishing || activity.isDestroyed || activityRef?.get() !== activity) {
                    fail("activity_destroyed")
                    return@runOnUiThread
                }
                var reg: ActivityResultLauncher<Intent>? = null
                try {
                    val key = "$prefix-$requestId"
                    reg = activity.activityResultRegistry.register(
                        key,
                        ActivityResultContracts.StartActivityForResult(),
                    ) { res ->
                        picker.onResult(
                            requestId,
                            res.resultCode,
                            Activity.RESULT_OK,
                            Activity.RESULT_CANCELED,
                            res.data?.data,
                        )
                    }
                    val activeReg = reg
                    val attached = picker.attachCleanup(requestId) {
                        activity.runOnUiThread {
                            try {
                                activeReg.unregister()
                            } catch (_: Throwable) {
                            }
                        }
                    }
                    if (!attached) {
                        return@runOnUiThread
                    }
                    activeReg.launch(intent)
                } catch (_: Throwable) {
                    try {
                        reg?.unregister()
                    } catch (_: Throwable) {
                    }
                    fail("picker_failed")
                }
            }
        }
    }

    private fun validateBackupUri(context: Context, uri: Uri): Boolean {
        val host = uri.host
        val providerPkg = if (!host.isNullOrEmpty()) {
            try {
                context.packageManager.resolveContentProvider(host, 0)?.packageName
            } catch (_: Throwable) {
                null
            }
        } else {
            null
        }
        return KalemBackupHelper.validateBackupUriParts(
            uriString = uri.toString(),
            scheme = uri.scheme,
            encodedAuthority = uri.encodedAuthority,
            userInfo = uri.userInfo,
            host = host,
            port = uri.port,
            encodedPath = uri.encodedPath,
            packageName = context.packageName,
            providerPackage = providerPkg,
        )
    }

    private fun isInsideBackupStaging(context: Context, rawPath: String): File? {
        return KalemBackupHelper.resolveStagingChild(context.dataDir, rawPath)
    }

    private fun pruneExpiredGrants(nowNs: Long) {
        for ((k, v) in saveGrants) {
            if (nowNs - v.createdAtNs > SAVE_TOKEN_TTL_NS) {
                saveGrants.remove(k, v)
            }
        }
        while (saveGrants.size >= MAX_SAVE_TOKENS) {
            val oldest = saveGrants.entries.minByOrNull { it.value.createdAtNs }?.key ?: break
            saveGrants.remove(oldest)
        }
    }

    private fun nextToken(): String {
        val bytes = ByteArray(16)
        secureRandom.nextBytes(bytes)
        val sb = StringBuilder(32)
        for (b in bytes) {
            sb.append(String.format("%02x", b))
        }
        return sb.toString()
    }

    @JvmStatic
    fun pickBackupSaveUri(context: Context, suggestedName: String): String {
        val activity = activityRef?.get()
        if (activity == null || activity.isFinishing || activity.isDestroyed) {
            return "E:activity_destroyed"
        }
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "application/zip"
            putExtra(Intent.EXTRA_TITLE, suggestedName)
        }
        val out = launchRequestBoundPicker(activity, savePicker, "kalem-backup-save", intent)
        return when (out) {
            is BackupPickerCoordinator.Outcome.Cancelled -> "CANCELLED"
            is BackupPickerCoordinator.Outcome.Failed -> "E:${out.code}"
            is BackupPickerCoordinator.Outcome.Selected -> {
                if (!validateBackupUri(context, out.value)) {
                    "E:invalid_uri"
                } else {
                    val nowNs = System.nanoTime()
                    pruneExpiredGrants(nowNs)
                    val token = nextToken()
                    saveGrants[token] = PendingGrant(out.value, nowNs)
                    "OK:$token"
                }
            }
        }
    }

    @JvmStatic
    fun discardSaveToken(token: String) {
        saveGrants.remove(token)
    }

    @JvmStatic
    fun writeStagedBackupToToken(context: Context, token: String, stagedZipPath: String): String {
        val grant = saveGrants.remove(token) ?: return "E:invalid_token"
        if (System.nanoTime() - grant.createdAtNs > SAVE_TOKEN_TTL_NS) {
            return "E:invalid_token"
        }
        if (!validateBackupUri(context, grant.uri)) {
            return "E:invalid_uri"
        }
        val src = isInsideBackupStaging(context, stagedZipPath) ?: return "E:io"
        if (!src.isFile) {
            return "E:io"
        }
        return try {
            val out = context.contentResolver.openOutputStream(grant.uri, "wt") ?: return "E:io"
            out.use { dst ->
                FileInputStream(src).use { input ->
                    val buf = ByteArray(COPY_CHUNK_SIZE)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        if (n > 0) dst.write(buf, 0, n)
                    }
                }
                dst.flush()
            }
            "OK"
        } catch (_: Throwable) {
            "E:io"
        }
    }

    @JvmStatic
    fun pickAndStageBackupImport(context: Context, destPath: String, maxBytes: Long): String {
        val activity = activityRef?.get()
        if (activity == null || activity.isFinishing || activity.isDestroyed) {
            return "E:activity_destroyed"
        }
        val dest = isInsideBackupStaging(context, destPath) ?: return "E:io"
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(
                Intent.EXTRA_MIME_TYPES,
                arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream"),
            )
        }
        val out = launchRequestBoundPicker(activity, openPicker, "kalem-backup-open", intent)
        return when (out) {
            is BackupPickerCoordinator.Outcome.Cancelled -> "CANCELLED"
            is BackupPickerCoordinator.Outcome.Failed -> "E:${out.code}"
            is BackupPickerCoordinator.Outcome.Selected -> {
                if (!validateBackupUri(context, out.value)) {
                    "E:invalid_uri"
                } else {
                    try {
                        val input = context.contentResolver.openInputStream(out.value) ?: return "E:io"
                        input.use { stream ->
                            KalemBackupHelper.copyBoundedStream(stream, dest, maxBytes)
                        }
                    } catch (_: Throwable) {
                        dest.delete()
                        "E:io"
                    }
                }
            }
        }
    }

    @JvmStatic
    private external fun nativeOnNetworkChanged(available: Boolean)

    @JvmStatic
    fun openInBrowser(context: Context, url: String): Boolean {
        if (url.length > MAX_URL_LEN || !url.startsWith("https://")) {
            return false
        }
        if (url.any { it.isWhitespace() || it.isISOControl() }) {
            return false
        }
        val uri = try {
            Uri.parse(url)
        } catch (_: Throwable) {
            return false
        }
        if (uri.scheme != "https" || uri.host.isNullOrEmpty()) {
            return false
        }
        val intent = Intent(Intent.ACTION_VIEW, uri).apply {
            addCategory(Intent.CATEGORY_BROWSABLE)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return try {
            context.startActivity(intent)
            true
        } catch (_: Throwable) {
            false
        }
    }

    @JvmStatic
    fun shareFile(context: Context, filePath: String, mimeType: String, title: String): Boolean {
        if (mimeType != "image/vnd.adobe.photoshop" && mimeType != "image/png") {
            return false
        }
        return try {
            val shareRoot = File(context.cacheDir, "share").canonicalFile
            val target = File(filePath).canonicalFile
            if (!target.path.startsWith(shareRoot.path + File.separator)) {
                return false
            }
            val size = target.length()
            if (!target.isFile || size <= 0L || size > MAX_SHARE_BYTES) {
                return false
            }
            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                target,
            )
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = mimeType
                putExtra(Intent.EXTRA_STREAM, uri)
                clipData = ClipData(target.name, arrayOf(mimeType), ClipData.Item(uri))
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(sendIntent, title).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            context.startActivity(chooser)
            true
        } catch (_: Throwable) {
            false
        }
    }

    @JvmStatic
    fun startNetworkMonitor(context: Context): Boolean {
        if (!networkRegistered.compareAndSet(false, true)) {
            return true
        }
        return try {
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            if (cm == null) {
                networkRegistered.set(false)
                return false
            }
            reportCurrentNetwork(cm)
            cm.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                    notifyNetwork(hasValidatedInternet(capabilities))
                }

                override fun onLost(network: Network) {
                    val active = cm.activeNetwork
                    if (active == null || active == network) {
                        notifyNetwork(false)
                    } else {
                        notifyNetwork(hasValidatedInternet(cm.getNetworkCapabilities(active)))
                    }
                }

                override fun onUnavailable() {
                    notifyNetwork(false)
                }
            })
            true
        } catch (_: Throwable) {
            networkRegistered.set(false)
            false
        }
    }

    private fun reportCurrentNetwork(cm: ConnectivityManager) {
        val active = cm.activeNetwork
        val caps = if (active != null) cm.getNetworkCapabilities(active) else null
        notifyNetwork(hasValidatedInternet(caps))
    }

    private fun hasValidatedInternet(caps: NetworkCapabilities?): Boolean {
        if (caps == null) return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
    }

    private fun notifyNetwork(available: Boolean) {
        try {
            nativeOnNetworkChanged(available)
        } catch (_: Throwable) {
        }
    }
}
