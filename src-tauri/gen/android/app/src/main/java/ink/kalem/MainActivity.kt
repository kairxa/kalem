package ink.kalem

import android.content.res.Configuration
import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject

class MainActivity : TauriActivity() {
  private var appWebView: WebView? = null
  private var lastImePx: Int = -1
  private var lastFullHeightDp: Int = 0
  private var barColor: Int = Color.parseColor("#100F0D")
  private var barLightIcons: Boolean = false

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    KalemBridge.attachBackupActivity(this)
    val night = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
    barColor = Color.parseColor(if (night) "#100F0D" else "#F1ECE1")
    barLightIcons = !night
    window.attributes = window.attributes.apply {
      layoutInDisplayCutoutMode =
        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
    }
    applySystemBars()
    installInsetPadding()
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    appWebView = webView
    if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
      val allowedOrigins = setOf("https://tauri.localhost", "http://tauri.localhost")
      WebViewCompat.addWebMessageListener(webView, "KalemAndroidChrome", allowedOrigins) { _, message, _, isMainFrame, _ ->
        if (!isMainFrame) return@addWebMessageListener
        val data = message.data ?: return@addWebMessageListener
        try {
          val json = JSONObject(data)
          val opaque = json.getInt("argb") or (0xFF shl 24)
          val lightIcons = json.getBoolean("lightIcons")
          runOnUiThread {
            if (isDestroyed) return@runOnUiThread
            barColor = opaque
            barLightIcons = lightIcons
            applySystemBars()
          }
        } catch (_: Exception) {
        }
      }
    }
    if (lastImePx >= 0) {
      dispatchImeInset(lastImePx, lastFullHeightDp)
    }
  }

  override fun onDestroy() {
    KalemBridge.detachBackupActivity(this)
    appWebView = null
    super.onDestroy()
  }

  override fun onResume() {
    super.onResume()
    applySystemBars()
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) {
      applySystemBars()
    }
  }

  private fun applySystemBars() {
    window.decorView.setBackgroundColor(barColor)
    findViewById<View>(android.R.id.content)?.setBackgroundColor(barColor)
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.show(WindowInsetsCompat.Type.statusBars())
    controller.isAppearanceLightStatusBars = barLightIcons
    controller.isAppearanceLightNavigationBars = barLightIcons
  }

  private fun reportMetrics(view: View, insets: WindowInsetsCompat) {
    val nonIme = insets.getInsets(
      WindowInsetsCompat.Type.statusBars()
        or WindowInsetsCompat.Type.displayCutout()
        or WindowInsetsCompat.Type.navigationBars()
    )
    val imeBottom = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
    val density = resources.displayMetrics.density.coerceAtLeast(1f)
    val imePx = ((imeBottom - nonIme.bottom).coerceAtLeast(0) / density).toInt()
    val contentHeightPx = (view.height - nonIme.top - nonIme.bottom).coerceAtLeast(0)
    val fullHeightDp = if (contentHeightPx > 0) (contentHeightPx / density).toInt() else 0
    if (imePx != lastImePx || fullHeightDp != lastFullHeightDp) {
      lastImePx = imePx
      lastFullHeightDp = fullHeightDp
      dispatchImeInset(imePx, fullHeightDp)
    }
  }

  private fun installInsetPadding() {
    val content = findViewById<View>(android.R.id.content) ?: return
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val safe = insets.getInsets(
        WindowInsetsCompat.Type.statusBars()
          or WindowInsetsCompat.Type.displayCutout()
          or WindowInsetsCompat.Type.navigationBars()
          or WindowInsetsCompat.Type.ime()
      )
      view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
      reportMetrics(view, insets)
      WindowInsetsCompat.CONSUMED
    }
    content.addOnLayoutChangeListener { view, _, _, _, _, _, _, _, _ ->
      val insets = ViewCompat.getRootWindowInsets(view) ?: return@addOnLayoutChangeListener
      reportMetrics(view, insets)
    }
    ViewCompat.requestApplyInsets(content)
  }

  private fun dispatchImeInset(imePx: Int, fullHeightDp: Int) {
    val wv = appWebView ?: return
    wv.post {
      if (!isDestroyed) {
        wv.evaluateJavascript("window.__kalemOnImeInset?.($imePx, true, $fullHeightDp)", null)
      }
    }
  }
}
