package app.lumen.companion

import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import java.lang.ref.WeakReference

class PanelWebActivity : AppCompatActivity() {

    private lateinit var webView: WebView
    private lateinit var sleepVeil: FrameLayout
    private val mainHandler = Handler(Looper.getMainLooper())
    private var currentUrl: String = ""
    private var lastBackPressMs: Long = 0L
    private var lastVeilTapMs: Long = 0L
    private var inSleepMode: Boolean = false
    private var screenOffReceiver: BroadcastReceiver? = null

    private val retryRunnable = Runnable {
        if (!isFinishing && !isDestroyed && !inSleepMode && currentUrl.isNotBlank()) {
            webView.loadUrl(currentUrl)
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        applyWakeAndLockscreenFlags(true)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    } else {
                        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                    }
            }
        }
        WindowCompat.setDecorFitsSystemWindows(window, false)
        hideSystemBars()

        val pairing = PairingStore(this)
        val rawUrl = intent.getStringExtra(EXTRA_URL)?.trim().orEmpty()
        currentUrl = rawUrl.ifBlank { pairing.lastPanelUrl().orEmpty() }
        if (currentUrl.isBlank()) {
            val host = pairing.lastPcHost()
            if (!host.isNullOrBlank()) {
                currentUrl = "http://$host:18768/"
            }
        }
        if (currentUrl.isBlank() || !isAllowedHttpUrl(currentUrl)) {
            Toast.makeText(this, "Сначала открой панель с ПК или отсканируй QR-код", Toast.LENGTH_LONG).show()
            finish()
            return
        }
        pairing.setLastPanelUrl(currentUrl)

        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        webView = WebView(this).apply {
            setBackgroundColor(Color.BLACK)
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.mediaPlaybackRequiresUserGesture = false
            settings.cacheMode = WebSettings.LOAD_NO_CACHE
            settings.useWideViewPort = true
            settings.loadWithOverviewMode = true
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_ALWAYS_ALLOW
            settings.userAgentString = "${settings.userAgentString} LumenCompanion/1.0"
            overScrollMode = View.OVER_SCROLL_NEVER
            isVerticalScrollBarEnabled = false
            isHorizontalScrollBarEnabled = false
            webChromeClient = object : WebChromeClient() {
                override fun getDefaultVideoPoster(): Bitmap =
                    Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888).apply {
                        eraseColor(Color.BLACK)
                    }
            }
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(
                    view: WebView?,
                    request: WebResourceRequest?,
                ): Boolean {
                    // Всегда остаёмся внутри встроенного браузера Lumen, не открываем сторонний
                    return false
                }

                override fun onReceivedError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    error: WebResourceError?,
                ) {
                    if (request?.isForMainFrame == true && !inSleepMode) {
                        mainHandler.removeCallbacks(retryRunnable)
                        mainHandler.postDelayed(retryRunnable, 3000L)
                    }
                }
            }
        }

        sleepVeil = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            visibility = View.GONE
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            val hint = TextView(this@PanelWebActivity).apply {
                text = "ПК выключен · ожидание сна экрана"
                setTextColor(Color.argb(65, 255, 255, 255))
                textSize = 12f
                gravity = Gravity.CENTER
                layoutParams = FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.WRAP_CONTENT,
                    FrameLayout.LayoutParams.WRAP_CONTENT,
                    Gravity.CENTER,
                )
            }
            addView(hint)
            setOnClickListener {
                val now = System.currentTimeMillis()
                if (now - lastVeilTapMs < 400L) {
                    finish()
                } else {
                    lastVeilTapMs = now
                }
            }
        }

        root.addView(webView)
        root.addView(sleepVeil)
        setContentView(root)
        activeRef = WeakReference(this)
        isVisibleNow = true
        webView.loadUrl(currentUrl)

        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    if (inSleepMode) {
                        finish()
                        return
                    }
                    val now = System.currentTimeMillis()
                    if (now - lastBackPressMs < 1800L) {
                        finish()
                    } else {
                        lastBackPressMs = now
                        Toast.makeText(
                            this@PanelWebActivity,
                            "Нажми «Назад» ещё раз для выхода из панели",
                            Toast.LENGTH_SHORT,
                        ).show()
                    }
                }
            },
        )
    }

    @Suppress("DEPRECATION")
    private fun applyWakeAndLockscreenFlags(keepOn: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(true)
            setTurnScreenOn(keepOn)
        }
        if (keepOn) {
            window.addFlags(
                WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON or
                    WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or
                    WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON,
            )
        } else {
            window.clearFlags(
                WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON or
                    WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON,
            )
        }
    }

    fun enterSleepMode(instantLocked: Boolean) {
        mainHandler.post {
            if (isFinishing || isDestroyed) return@post
            inSleepMode = true
            mainHandler.removeCallbacks(retryRunnable)
            applyWakeAndLockscreenFlags(false)
            runCatching {
                webView.evaluateJavascript(
                    "window.__lumenSetWakeLock && window.__lumenSetWakeLock(false)",
                    null,
                )
            }
            if (instantLocked) {
                finish()
                return@post
            }
            window.attributes = window.attributes.apply {
                screenBrightness = 0.01f
            }
            sleepVeil.visibility = View.VISIBLE
            runCatching {
                webView.onPause()
                webView.pauseTimers()
            }
            registerScreenOffCloser()
        }
    }

    fun wakeFromSleepMode(nextUrl: String? = null) {
        mainHandler.post {
            if (isFinishing || isDestroyed) return@post
            unregisterScreenOffCloser()
            val wasSleeping = inSleepMode
            inSleepMode = false
            sleepVeil.visibility = View.GONE
            window.attributes = window.attributes.apply {
                screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
            }
            applyWakeAndLockscreenFlags(true)
            hideSystemBars()
            runCatching {
                webView.resumeTimers()
                webView.onResume()
            }
            val clean = nextUrl?.trim().orEmpty()
            if (clean.isNotBlank() && isAllowedHttpUrl(clean) && (clean != currentUrl || wasSleeping)) {
                currentUrl = clean
                PairingStore(this).setLastPanelUrl(currentUrl)
                webView.loadUrl(currentUrl)
            } else if (wasSleeping && currentUrl.isNotBlank()) {
                webView.loadUrl(currentUrl)
            }
            runCatching {
                webView.evaluateJavascript(
                    "window.__lumenSetWakeLock && window.__lumenSetWakeLock(true)",
                    null,
                )
            }
        }
    }

    private fun registerScreenOffCloser() {
        if (screenOffReceiver != null) return
        val rx = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                if (intent?.action == Intent.ACTION_SCREEN_OFF && inSleepMode) {
                    finish()
                }
            }
        }
        screenOffReceiver = rx
        runCatching {
            registerReceiver(rx, IntentFilter(Intent.ACTION_SCREEN_OFF))
        }
    }

    private fun unregisterScreenOffCloser() {
        val rx = screenOffReceiver ?: return
        screenOffReceiver = null
        runCatching { unregisterReceiver(rx) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val nextUrl = intent.getStringExtra(EXTRA_URL)?.trim().orEmpty()
        wakeFromSleepMode(nextUrl.ifBlank { null })
    }

    override fun onResume() {
        super.onResume()
        isVisibleNow = true
        activeRef = WeakReference(this)
        runCatching {
            getSystemService(NotificationManager::class.java)?.cancel(DeviceActions.PANEL_OPEN_NOTIF_ID)
        }
        hideSystemBars()
    }

    override fun onPause() {
        isVisibleNow = false
        super.onPause()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars()
    }

    override fun onDestroy() {
        isVisibleNow = false
        if (activeRef?.get() === this) {
            activeRef = null
        }
        unregisterScreenOffCloser()
        mainHandler.removeCallbacks(retryRunnable)
        runCatching { webView.destroy() }
        super.onDestroy()
    }

    @Suppress("DEPRECATION")
    private fun hideSystemBars() {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            window.decorView.systemUiVisibility = (
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                    or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    or View.SYSTEM_UI_FLAG_FULLSCREEN
                )
        }
    }

    companion object {
        const val EXTRA_URL = "panel_url"

        @Volatile
        var isVisibleNow: Boolean = false
            private set

        @Volatile
        private var activeRef: WeakReference<PanelWebActivity>? = null

        fun sleepCurrent(instantLocked: Boolean) {
            activeRef?.get()?.enterSleepMode(instantLocked)
        }

        fun wakeCurrent(nextUrl: String? = null): Boolean {
            val act = activeRef?.get() ?: return false
            if (act.isFinishing || act.isDestroyed) return false
            act.wakeFromSleepMode(nextUrl)
            return true
        }

        fun isAllowedHttpUrl(raw: String): Boolean {
            val scheme = runCatching { Uri.parse(raw).scheme?.lowercase() }.getOrNull()
            return scheme == "http" || scheme == "https"
        }
    }
}
