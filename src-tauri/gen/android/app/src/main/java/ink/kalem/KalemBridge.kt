package ink.kalem

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import java.util.concurrent.atomic.AtomicBoolean

object KalemBridge {
    private const val MAX_URL_LEN = 2048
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
