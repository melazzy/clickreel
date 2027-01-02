package app.clickreel

import android.annotation.SuppressLint
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PixelFormat
import android.os.Build
import android.os.SystemClock
import android.view.ContextThemeWrapper
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import android.view.WindowManager.LayoutParams.*
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import kotlin.math.hypot
import kotlin.math.roundToInt

/** The floating bar, the numbered markers, and the panel that edits one step. */
@SuppressLint("ClickableViewAccessibility", "ViewConstructor")
class Overlay(private val service: ClickService) {
    private val c = ContextThemeWrapper(service, R.style.App)
    private val windows = service.getSystemService(WindowManager::class.java)
    private val store = Store.get(service)
    private val slop = ViewConfiguration.get(service).scaledTouchSlop

    private val markers = ArrayList<Marker>()
    private val lines = Lines()
    private var editor: View? = null
    private var recorder: Recorder? = null
    private val onStore: () -> Unit = { refresh() }

    private lateinit var status: TextView
    private lateinit var playIcon: ImageView
    private lateinit var playLabel: TextView
    private lateinit var tools: List<View>
    private lateinit var play: View
    private var folded = false
    private val bar = makeBar()
    private val barAt = params(WRAP, WRAP, 0).apply {
        x = c.dp(8)
        y = c.dp(120)
    }

    private val tick = object : Runnable {
        override fun run() {
            val r = service.runner ?: return
            val wait = (r.beginsAt - System.nanoTime()) / 1_000_000_000
            status.text = when {
                r.beginsAt == Long.MAX_VALUE -> ""
                System.nanoTime() < r.beginsAt -> if (wait >= 60) "${wait / 60 + 1} min" else "${wait + 1}"
                else -> "${r.clicks}"
            }
            markers.forEach { it.lit = it.step == r.step }
            bar.postDelayed(this, 80)
        }
    }

    /** Brings the bar back in reach, after turning the phone or unfolding. */
    fun keepBarOnScreen() {
        bar.measure(View.MeasureSpec.UNSPECIFIED, View.MeasureSpec.UNSPECIFIED)
        val s = screen()
        barAt.x = barAt.x.coerceIn(0, (s.x - bar.measuredWidth).coerceAtLeast(0))
        barAt.y = barAt.y.coerceIn(0, (s.y - bar.measuredHeight - c.dp(8)).coerceAtLeast(0))
        if (bar.isAttachedToWindow) windows.updateViewLayout(bar, barAt)
    }

    fun show() {
        keepBarOnScreen()
        windows.addView(lines, params(MATCH, MATCH, FLAG_NOT_TOUCHABLE))
        windows.addView(bar, barAt)
        store.watch(onStore)
        refresh()
    }

    fun close() {
        store.unwatch(onStore)
        recorder?.let { windows.removeView(it) }
        recorder = null
        closeEditor()
        markers.forEach { windows.removeView(it) }
        markers.clear()
        windows.removeView(lines)
        windows.removeView(bar)
    }

    fun say(s: String) = Toast.makeText(c, s, Toast.LENGTH_LONG).show()

    /** All windows use whole-screen coordinates, the same ones gestures use. */
    private fun params(w: Int, h: Int, extra: Int) = LayoutParams(
        w, h, TYPE_ACCESSIBILITY_OVERLAY,
        FLAG_NOT_FOCUSABLE or FLAG_LAYOUT_IN_SCREEN or FLAG_LAYOUT_NO_LIMITS or extra,
        PixelFormat.TRANSLUCENT,
    ).apply {
        gravity = Gravity.TOP or Gravity.LEFT
        if (Build.VERSION.SDK_INT >= 30) {
            layoutInDisplayCutoutMode = LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            fitInsetsTypes = 0
        } else if (Build.VERSION.SDK_INT >= 28) {
            layoutInDisplayCutoutMode = LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
    }

    // ---- the bar -------------------------------------------------------

    private fun tool(icon: Int, label: String, onClick: () -> Unit): Triple<LinearLayout, ImageView, TextView> {
        val i = c.picture(icon, R.color.text)
        val t = c.text(label, 11f).apply { maxLines = 1 }
        val v = c.column(i.size(c.dp(20), c.dp(20)), t.size(WRAP, WRAP, top = c.dp(2))).apply {
            gravity = Gravity.CENTER
            press(0, 10)
            contentDescription = label
            setOnClickListener { onClick() }
            size(c.dp(50), c.dp(48))
        }
        return Triple(v, i, t)
    }

    private fun makeBar(): View {
        val handle = View(c).apply { background = shape(c.getColor(R.color.muted), c.dp(2)) }
        status = c.text("", 12f, bold = true).apply { gravity = Gravity.CENTER }
        val (p, pi, pl) = tool(R.drawable.ic_play, "Start") { if (service.runner == null) service.start() else service.stop() }
        play = p
        playIcon = pi
        playLabel = pl
        tools = listOf(
            tool(R.drawable.ic_tap, "Tap") { addTap() }.first,
            tool(R.drawable.ic_swipe, "Swipe") { addSwipe() }.first,
            tool(R.drawable.ic_record, "Record") { toggleRecording() }.first,
            tool(R.drawable.ic_edit, "Options") {
                service.startActivity(Intent(service, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }.first,
            tool(R.drawable.ic_close, "Close") { service.hide() }.first,
        )
        val grip = FrameLayout(c).apply {
            addView(handle, FrameLayout.LayoutParams(c.dp(22), c.dp(4), Gravity.CENTER))
            contentDescription = "Move or fold the controls"
            size(c.dp(50), c.dp(24))
        }
        val all = c.column(grip, status.size(c.dp(50), WRAP), play).apply {
            tools.forEach { addView(it) }
            setPadding(c.dp(3), 0, c.dp(3), c.dp(3))
            background = shape(c.getColor(R.color.panel), c.dp(14), c.getColor(R.color.line))
        }
        drag(grip, all, { barAt }, onClick = {
            folded = !folded
            arrange()
            keepBarOnScreen()
        }) {}
        arrange()
        return all
    }

    /** Shows only the buttons that make sense now. */
    private fun arrange() {
        val running = service.runner != null
        val recording = recorder != null
        fun show(v: View, on: Boolean) { v.visibility = if (on) View.VISIBLE else View.GONE }
        show(status, running)
        show(play, !recording)
        tools.forEachIndexed { i, v -> show(v, if (recording) i == 2 else !running && !folded) }
        playIcon.setImageResource(if (running) R.drawable.ic_stop else R.drawable.ic_play)
        playLabel.text = if (running) "Stop" else "Start"
        play.contentDescription = playLabel.text
        play.press(c.getColor(if (running) R.color.danger else R.color.accent), 11)
        val ink = c.getColor(if (running) R.color.on_danger else R.color.on_accent)
        playIcon.setColorFilter(ink)
        playLabel.setTextColor(ink)
    }

    fun runChanged() {
        val on = service.runner != null
        closeEditor()
        arrange()
        // The markers have to let the taps through to what's underneath.
        markers.forEach { it.through(on) }
        if (on) barAt.flags = barAt.flags or FLAG_KEEP_SCREEN_ON else barAt.flags = barAt.flags and FLAG_KEEP_SCREEN_ON.inv()
        windows.updateViewLayout(bar, barAt)
        bar.removeCallbacks(tick)
        if (on) tick.run() else markers.forEach { it.lit = false }
    }

    private fun screen(): Spot {
        if (Build.VERSION.SDK_INT >= 30) return windows.maximumWindowMetrics.bounds.let { Spot(it.width(), it.height()) }
        val p = android.graphics.Point()
        @Suppress("DEPRECATION") windows.defaultDisplay.getRealSize(p)
        return Spot(p.x, p.y)
    }

    /** New steps land a little apart, so they don't hide each other. */
    private fun fresh(): Spot {
        val s = screen()
        val n = store.profile.steps.size % 6
        return Spot(s.x / 2 + c.dp(20) * (n - 2), s.y / 2 + c.dp(48) * (n - 2))
    }
    private fun addTap() = store.addSteps(listOf(Step.tap(fresh())))
    private fun addSwipe() = fresh().let { store.addSteps(listOf(Step.swipe(it.copy(y = it.y + c.dp(100)), it.copy(y = it.y - c.dp(100))))) }

    // ---- markers -------------------------------------------------------

    fun refresh() {
        // Bigger lists would cover the screen and slow it down; the app still shows them all.
        val wanted = ArrayList<Triple<Int, Boolean, Spot>>()
        for ((i, s) in store.profile.steps.withIndex()) {
            if (wanted.size >= 60) break
            if (!s.enabled || s.kind == Kind.OTHER || recorder != null) continue
            s.at?.let { wanted += Triple(i, false, it) }
            if (s.kind == Kind.SWIPE) s.to?.let { wanted += Triple(i, true, it) }
        }
        while (markers.size > wanted.size) windows.removeView(markers.removeAt(markers.size - 1))
        for ((n, w) in wanted.withIndex()) {
            val m = markers.getOrNull(n) ?: Marker().also {
                markers += it
                windows.addView(it, it.at)
            }
            m.set(w.first, w.second, w.third)
        }
        lines.invalidate()
    }

    private inner class Marker : View(c) {
        val r = c.dp(22)
        val at = params(r * 2, r * 2, 0)
        var step = 0
        private var end = false
        var lit = false
            set(v) {
                if (field != v) invalidate()
                field = v
            }
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textAlign = Paint.Align.CENTER
            typeface = medium
            strokeWidth = c.dp(2).toFloat()
        }

        init {
            drag(this, this, { at }, onClick = { edit(step) }) {
                // Read back where the window really is, in case Android moved it.
                val l = IntArray(2)
                getLocationOnScreen(l)
                val spot = Spot(l[0] + r, l[1] + r)
                val s = store.profile.steps.getOrNull(step) ?: return@drag
                store.setStep(step, if (end) s.copy(to = spot) else s.copy(at = spot))
            }
        }

        fun set(step: Int, end: Boolean, spot: Spot) {
            this.step = step
            this.end = end
            contentDescription = "Step ${step + 1}" + if (end) ", end of swipe" else ""
            at.x = spot.x - r
            at.y = spot.y - r
            windows.updateViewLayout(this, at)
            invalidate()
        }

        fun through(on: Boolean) {
            at.flags = if (on) at.flags or FLAG_NOT_TOUCHABLE else at.flags and FLAG_NOT_TOUCHABLE.inv()
            alpha = if (on) 0.55f else 1f
            windows.updateViewLayout(this, at)
        }

        override fun onDraw(g: Canvas) {
            val m = width / 2f
            val hollow = end && !lit
            paint.style = Paint.Style.FILL
            paint.color = c.getColor(if (hollow) R.color.panel else R.color.accent)
            g.drawCircle(m, m, m * 0.8f, paint)
            paint.style = Paint.Style.STROKE
            paint.color = c.getColor(if (hollow) R.color.accent else R.color.on_accent)
            g.drawCircle(m, m, m * 0.8f, paint)
            paint.style = Paint.Style.FILL
            paint.textSize = m * 0.75f
            g.drawText("${step + 1}", m, m - (paint.ascent() + paint.descent()) / 2, paint)
        }
    }

    /** Joins the two ends of each swipe. */
    private inner class Lines : View(c) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = c.getColor(R.color.accent)
            strokeWidth = c.dp(3).toFloat()
        }
        private val l = IntArray(2)
        override fun onDraw(g: Canvas) {
            if (recorder != null) return
            getLocationOnScreen(l)
            g.translate(-l[0].toFloat(), -l[1].toFloat())
            for (s in store.profile.steps) {
                val a = s.at ?: continue
                val b = s.to ?: continue
                if (s.enabled) g.drawLine(a.x.toFloat(), a.y.toFloat(), b.x.toFloat(), b.y.toFloat(), paint)
            }
        }
    }

    /** Lets [handle] move the window of [view]; a touch that doesn't move is a click. */
    private fun drag(handle: View, view: View, at: () -> LayoutParams, onClick: () -> Unit = {}, onDrop: () -> Unit) {
        var x0 = 0f
        var y0 = 0f
        var px = 0
        var py = 0
        var moving = false
        handle.setOnClickListener { onClick() }
        handle.setOnTouchListener { v, e ->
            val p = at()
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    x0 = e.rawX; y0 = e.rawY; px = p.x; py = p.y; moving = false
                }
                MotionEvent.ACTION_MOVE -> {
                    if (hypot(e.rawX - x0, e.rawY - y0) > slop) moving = true
                    if (moving) {
                        p.x = px + (e.rawX - x0).roundToInt()
                        p.y = py + (e.rawY - y0).roundToInt()
                        windows.updateViewLayout(view, p)
                    }
                }
                // The window catches up with its last move a frame later.
                MotionEvent.ACTION_UP -> if (moving) view.postDelayed(onDrop, 50) else v.performClick()
            }
            true
        }
    }

    // ---- editing one step ----------------------------------------------

    private fun closeEditor() {
        editor?.let { windows.removeView(it) }
        editor = null
    }

    private fun edit(i: Int) {
        closeEditor()
        val s = store.profile.steps.getOrNull(i) ?: return
        fun put(f: (Step) -> Step) {
            store.profile.steps.getOrNull(i)?.let { store.setStep(i, f(it)) }
        }
        val body = c.column().apply {
            setPadding(c.dp(12), c.dp(10), c.dp(12), c.dp(12))
            background = shape(c.getColor(R.color.panel), c.dp(16), c.getColor(R.color.line))
        }
        body.addView(
            c.line(
                c.text("Step ${i + 1}", 16f, bold = true).grow(),
                c.button("Remove") {
                    closeEditor()
                    store.removeStep(i)
                }.apply { press(0, 10) },
                c.button("Done", true) { closeEditor() }.size(WRAP, WRAP, left = c.dp(4)),
            ).wide(),
        )
        val cells = ArrayList<View>()
        fun stepper(label: String, value: Long, choices: LongArray, say: (Long) -> String, set: (Long) -> Unit) {
            var now = value
            val shown = c.text(say(now), 14f, bold = true).apply {
                gravity = Gravity.CENTER
                maxLines = 1
            }
            fun key(sign: String, what: String, next: () -> Long?) = c.button(sign) {
                next()?.let {
                    now = it
                    shown.text = say(it)
                    set(it)
                }
            }.apply {
                contentDescription = "$label: $what"
                setPadding(0, 0, 0, 0)
                press(0, 10)
                size(c.dp(40), c.dp(48))
            }
            val field = c.line(
                key("−", "less") { choices.lastOrNull { it < now } },
                shown.grow(),
                key("+", "more") { choices.firstOrNull { it > now } },
            ).apply { background = shape(c.getColor(R.color.field), c.dp(10)) }
            cells += c.column(c.text(label, 12f, R.color.muted), field.wide(top = c.dp(3)))
        }
        if (s.kind == Kind.TAP) stepper("Hold for", s.holdMs, TIMES, ::sayMs) { v -> put { it.copy(holdMs = v) } }
        if (s.kind == Kind.SWIPE || s.kind == Kind.SCROLL) stepper("Take", s.holdMs, TIMES, ::sayMs) { v -> put { it.copy(holdMs = v) } }
        stepper("Then wait", s.delayMs, WAITS, ::sayMs) { v -> put { it.copy(delayMs = v) } }
        stepper("Repeat", s.repeat.toLong(), COUNTS, { "$it ×" }) { v -> put { it.copy(repeat = v.toInt()) } }
        stepper("Between repeats", s.gapMs, WAITS, ::sayMs) { v -> put { it.copy(gapMs = v) } }
        for (pair in cells.chunked(2)) {
            pair.forEachIndexed { n, v -> v.size(0, WRAP, 1f, left = if (n > 0) c.dp(8) else 0) }
            body.addView(c.line(*pair.toTypedArray()).wide(top = c.dp(8)))
        }
        body.addView(c.text("For exact numbers, use Options.", 12f, R.color.muted).wide(top = c.dp(8)))
        val all = screen()
        val at = s.at ?: Spot(0, 0)
        val p = params(minOf(c.dp(320), all.x - c.dp(16)), WRAP, 0).apply {
            // Away from the spot being edited, and clear of the bar.
            val barLeft = barAt.x + bar.width / 2 < all.x / 2
            if (all.x > all.y) {
                val left = at.x > all.x / 2
                gravity = Gravity.CENTER_VERTICAL or if (left) Gravity.LEFT else Gravity.RIGHT
                x = if (left == barLeft) c.dp(76) else c.dp(8)
            } else {
                gravity = (if (barLeft) Gravity.RIGHT else Gravity.LEFT) or if (at.y < all.y / 2) Gravity.BOTTOM else Gravity.TOP
                x = c.dp(8)
                y = c.dp(56)
            }
        }
        editor = body
        windows.addView(body, p)
    }

    // ---- recording -----------------------------------------------------

    private fun toggleRecording() {
        val r = recorder
        if (r == null) {
            val new = Recorder()
            recorder = new
            refresh()
            windows.addView(new, new.at)
            // Put the bar back on top, so it can be reached.
            windows.removeView(bar)
            windows.addView(bar, barAt)
            say("Tap, hold or swipe. Tap Finish when you're done.")
        } else {
            windows.removeView(r)
            recorder = null
            if (r.steps.isEmpty()) refresh() else store.addSteps(r.steps)
        }
        val on = recorder != null
        arrange()
        val rec = tools[2] as LinearLayout
        (rec.getChildAt(0) as ImageView).setColorFilter(c.getColor(if (on) R.color.danger else R.color.text))
        (rec.getChildAt(1) as TextView).text = if (on) "Finish" else "Record"
        rec.contentDescription = if (on) "Finish recording" else "Record"
    }

    /**
     * Covers the screen to see each touch, then steps aside and repeats the
     * touch for the app underneath, so what's being recorded carries on.
     */
    private inner class Recorder : View(c) {
        val steps = ArrayList<Step>()
        val at = params(MATCH, MATCH, 0)
        private var down = 0L
        private var up = 0L
        private var from = Spot(0, 0)
        private val paint = Paint().apply {
            style = Paint.Style.STROKE
            color = c.getColor(R.color.danger)
            strokeWidth = c.dp(6).toFloat()
        }

        override fun onDraw(g: Canvas) = g.drawRect(0f, 0f, width.toFloat(), height.toFloat(), paint)

        override fun onTouchEvent(e: MotionEvent): Boolean {
            val here = Spot(e.rawX.roundToInt(), e.rawY.roundToInt())
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    from = here
                    down = SystemClock.uptimeMillis()
                    // The wait belongs to the step before this touch.
                    if (steps.isNotEmpty()) steps[steps.size - 1] = steps.last().copy(delayMs = (down - up).coerceAtLeast(0))
                }
                MotionEvent.ACTION_UP -> {
                    up = SystemClock.uptimeMillis()
                    val ms = (up - down).coerceAtLeast(1)
                    val far = hypot((here.x - from.x).toFloat(), (here.y - from.y).toFloat()) > slop
                    val s = (if (far) Step.swipe(from, here) else Step.tap(from)).copy(holdMs = ms, delayMs = 500)
                    steps += s
                    pass(s)
                }
            }
            return true
        }

        private fun pass(s: Step) {
            at.flags = at.flags or FLAG_NOT_TOUCHABLE
            windows.updateViewLayout(this, at)
            // Give Android a moment to act on that before touching.
            postDelayed({
                Thread {
                    val a = s.at!!
                    val b = s.to ?: a
                    val t = Stroke(a.x.toFloat(), a.y.toFloat(), b.x.toFloat(), b.y.toFloat(), 0, s.holdMs)
                    if (t.ms > Runner.LONG_MS) service.long(t) { true } else service.play(listOf(t))
                    post {
                        if (recorder !== this) return@post
                        up = SystemClock.uptimeMillis()
                        at.flags = at.flags and FLAG_NOT_TOUCHABLE.inv()
                        windows.updateViewLayout(this, at)
                    }
                }.start()
            }, 60)
        }
    }

    private companion object {
        const val WRAP = LayoutParams.WRAP_CONTENT
        const val MATCH = LayoutParams.MATCH_PARENT
        val TIMES = longArrayOf(
            1, 5, 10, 20, 30, 50, 75, 100, 150, 200, 300, 400, 500, 750, 1000, 1500, 2000, 3000, 4000, 5000, 7000,
            10_000, 15_000, 20_000, 30_000, 45_000, 60_000, 120_000, 180_000, 300_000, 600_000, 1_800_000, 3_600_000,
        )
        val WAITS = longArrayOf(0) + TIMES
        val COUNTS = longArrayOf(1, 2, 3, 4, 5, 6, 8, 10, 15, 20, 30, 50, 75, 100, 200, 500, 1000, 5000, 10_000)
    }
}
