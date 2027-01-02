package app.clickreel

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.accessibilityservice.GestureDescription.StrokeDescription
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.graphics.Path
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.view.KeyEvent
import android.view.accessibility.AccessibilityEvent
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.min

/** The part Android lets tap the screen. It also owns the floating controls. */
class ClickService : AccessibilityService(), Fingers {
    private val main = Handler(Looper.getMainLooper())
    private val callbacks = HandlerThread("clickreel-gestures").apply { start() }
    private val callbackHandler by lazy { Handler(callbacks.looper) }

    private var overlay: Overlay? = null
    var runner: Runner? = null
        private set

    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) = stop()
    }

    override fun onServiceConnected() {
        instance = this
        registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF))
        onChange?.invoke()
    }

    override fun onDestroy() {
        stop()
        hide()
        if (instance === this) {
            instance = null
            runCatching { unregisterReceiver(screenOff) }
        }
        callbacks.quitSafely()
        onChange?.invoke()
        super.onDestroy()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {}
    override fun onInterrupt() {}
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        overlay?.keepBarOnScreen()
        overlay?.refresh()
    }

    /** Volume down stops a run, for when tapping is too fast to hit the Stop button. */
    override fun onKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode != KeyEvent.KEYCODE_VOLUME_DOWN || runner == null) return false
        stop()
        return true
    }

    val showing get() = overlay != null
    fun show() {
        if (overlay == null) overlay = Overlay(this).also { it.show() }
        onChange?.invoke()
    }
    fun hide() {
        stop()
        overlay?.close()
        overlay = null
        onChange?.invoke()
    }

    fun start() {
        if (runner != null) return
        val p = Store.get(this).profile
        if (p.steps.none { it.enabled && it.kind != Kind.OTHER }) {
            overlay?.say("Add a tap or swipe first")
            return
        }
        runner = Runner(p, this) { r ->
            main.post {
                if (runner === r) {
                    runner = null
                    overlay?.runChanged()
                    r.problem?.let { overlay?.say(it) }
                }
            }
        }.also { it.start() }
        overlay?.runChanged()
    }
    fun stop() {
        runner?.finish()
    }

    // ---- touching the screen -------------------------------------------

    override fun play(strokes: List<Stroke>): Boolean {
        val g = GestureDescription.Builder()
        for (s in strokes) g.addStroke(StrokeDescription(path(s.x1, s.y1, s.x2, s.y2), s.start, s.ms))
        return send(g.build(), strokes.last().let { it.start + it.ms })
    }

    override fun long(s: Stroke, more: () -> Boolean): Boolean {
        val began = System.nanoTime()
        fun along(ms: Long): Pair<Float, Float> {
            val k = min(1f, ms.toFloat() / s.ms)
            return s.x1 + (s.x2 - s.x1) * k to s.y1 + (s.y2 - s.y1) * k
        }
        var (x, y) = along(0)
        var piece: StrokeDescription? = null
        while (true) {
            val at = (System.nanoTime() - began) / 1_000_000
            val left = s.ms - at
            val last = left <= PIECE_MS || !more()
            // Being stopped lifts the finger where it is instead of finishing the swipe.
            val ms = if (!more()) 1 else left.coerceIn(1, PIECE_MS)
            val (nx, ny) = if (more()) along(at + ms) else x to y
            val path = path(x, y, nx, ny)
            val next = piece?.continueStroke(path, 0, ms, !last) ?: StrokeDescription(path, 0, ms, !last)
            if (!send(GestureDescription.Builder().addStroke(next).build(), ms)) return false
            if (last) return true
            piece = next
            x = nx
            y = ny
        }
    }

    private fun path(x1: Float, y1: Float, x2: Float, y2: Float) = Path().apply {
        moveTo(x1, y1)
        if (x1 != x2 || y1 != y2) lineTo(x2, y2)
    }

    /** Sends one gesture and waits for Android to say how it went. */
    private fun send(g: GestureDescription, ms: Long): Boolean {
        val over = CountDownLatch(1)
        var ok = false
        val result = object : GestureResultCallback() {
            override fun onCompleted(d: GestureDescription?) {
                ok = true
                over.countDown()
            }
            override fun onCancelled(d: GestureDescription?) = over.countDown()
        }
        if (!dispatchGesture(g, result, callbackHandler)) return false
        over.await(ms + 2000, TimeUnit.MILLISECONDS)
        return ok
    }

    companion object {
        private const val PIECE_MS = 100L
        var instance: ClickService? = null
            private set
        /** Tells the open app screen that the service came, went, or changed. */
        var onChange: (() -> Unit)? = null
    }
}
