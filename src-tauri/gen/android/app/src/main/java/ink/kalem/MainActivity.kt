package ink.kalem

import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : TauriActivity() {
  private var appWebView: WebView? = null
  private var lastImePx: Int = -1
  private var lastFullHeightDp: Int = 0

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    window.attributes = window.attributes.apply {
      layoutInDisplayCutoutMode =
        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
    }
    applyImmersiveStatusBar()
    installInsetPadding()
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    appWebView = webView
    if (lastImePx >= 0) {
      dispatchImeInset(lastImePx, lastFullHeightDp)
    }
  }

  override fun onDestroy() {
    appWebView = null
    super.onDestroy()
  }

  override fun onResume() {
    super.onResume()
    applyImmersiveStatusBar()
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) {
      applyImmersiveStatusBar()
    }
  }

  private fun applyImmersiveStatusBar() {
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.systemBarsBehavior =
      WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    controller.hide(WindowInsetsCompat.Type.statusBars())
  }

  private fun reportMetrics(view: View, insets: WindowInsetsCompat) {
    val nonIme = insets.getInsets(
      WindowInsetsCompat.Type.displayCutout()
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
        WindowInsetsCompat.Type.displayCutout()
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
