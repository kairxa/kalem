package ink.kalem

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import androidx.core.content.FileProvider
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

object KalemBridge {
    private const val MAX_URL_LEN = 2048
    private const val MAX_SHARE_BYTES = 67_108_864L
    private val networkRegistered = AtomicBoolean(false)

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
