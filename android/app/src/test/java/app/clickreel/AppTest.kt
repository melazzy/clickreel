package app.clickreel

import android.accessibilityservice.GestureDescription
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.RectF
import android.os.Looper
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.TextView
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowWindowManagerImpl
import java.io.File

/** The app, its floating controls and its saved files, on Android's own framework code. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w411dp-h914dp-xxhdpi")
class AppTest {
    private lateinit var service: ClickService
    private val store get() = Store.get(RuntimeEnvironment.getApplication())

    @Before fun connect() {
        val f = Store::class.java.getDeclaredField("it").apply { isAccessible = true }
        f.set(null, null)
        service = Robolectric.setupService(ClickService::class.java)
        ClickService::class.java.getDeclaredMethod("onServiceConnected").apply { isAccessible = true }.invoke(service)
    }
    @After fun disconnect() = service.onDestroy()

    private fun idle() = shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(200))
    private fun windows(): List<View> =
        Shadow.extract<ShadowWindowManagerImpl>(service.getSystemService(WindowManager::class.java)).views.toList()
    private fun all(v: View): List<View> = listOf(v) + if (v is ViewGroup) (0 until v.childCount).flatMap { all(v.getChildAt(it)) } else emptyList()
    private fun named(name: String) = windows().flatMap(::all).first {
        it.isShown && (it.contentDescription?.toString() == name || (it is TextView && it.text.toString() == name))
    }
    private fun press(name: String) { assertTrue(named(name).performClick()); idle() }
    private fun marker(name: String) = windows().firstOrNull { it.contentDescription == name }
    private fun draw(v: View, file: String) {
        val b = Bitmap.createBitmap(v.width, v.height, Bitmap.Config.ARGB_8888)
        v.draw(Canvas(b))
        File("build/screens").apply { mkdirs() }.resolve(file).outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun `tap and swipe buttons add steps and markers`() {
        service.show()
        press("Tap"); press("Swipe")
        assertEquals(listOf(Kind.TAP, Kind.SWIPE), store.profile.steps.map { it.kind })
        assertNotNull(marker("Step 1")); assertNotNull(marker("Step 2")); assertNotNull(marker("Step 2, end of swipe"))
        val at = marker("Step 1")!!.layoutParams as WindowManager.LayoutParams
        val step = store.profile.steps[0].at!!
        assertEquals(step, Spot(at.x + at.width / 2, at.y + at.height / 2))
    }

    @Test fun `tapping a marker edits that step`() {
        service.show()
        press("Tap"); press("Step 1")
        press("Hold for: more")
        assertEquals(50L, store.profile.steps[0].holdMs)
        press("Repeat: more"); press("Then wait: less")
        assertEquals(2, store.profile.steps[0].repeat)
        assertEquals(150L, store.profile.steps[0].delayMs)
        press("Remove")
        assertTrue(store.profile.steps.isEmpty())
        assertNull(marker("Step 1"))
    }

    @Test fun `dragging a marker moves its window`() {
        service.show()
        press("Tap")
        val m = marker("Step 1")!!
        val at = m.layoutParams as WindowManager.LayoutParams
        val x = at.x
        fun send(a: Int, x: Float, y: Float) = m.dispatchTouchEvent(MotionEvent.obtain(0, 0, a, x, y, 0))
        send(MotionEvent.ACTION_DOWN, 10f, 10f); send(MotionEvent.ACTION_MOVE, 210f, 10f); send(MotionEvent.ACTION_UP, 210f, 10f)
        assertEquals(x + 200, at.x)
    }

    @Test fun `running lets taps through the markers and sends real gestures`() {
        shadowOf(service).setCanDispatchGestures(true)
        store.addSteps(listOf(Step.tap(Spot(300, 400)).copy(delayMs = 20), Step.swipe(Spot(100, 900), Spot(700, 900)).copy(holdMs = 200, delayMs = 20)))
        service.show()
        val m = marker("Step 1")!!
        press("Start")
        assertTrue((m.layoutParams as WindowManager.LayoutParams).flags and WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE != 0)
        named("Stop")
        for (i in 0..100) if (shadowOf(service).gesturesDispatched.isEmpty()) Thread.sleep(10)
        val g: GestureDescription = shadowOf(service).gesturesDispatched[0].description()
        assertEquals(2, g.strokeCount)
        fun box(i: Int) = RectF().also { g.getStroke(i).path.computeBounds(it, true) }
        assertEquals(300f, box(0).left, .5f); assertEquals(400f, box(0).top, .5f)
        assertEquals(100f, box(1).left, .5f); assertEquals(700f, box(1).right, .5f)
        assertEquals(200L, g.getStroke(1).duration)

        val key = KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN)
        val onKey = ClickService::class.java.getDeclaredMethod("onKeyEvent", KeyEvent::class.java).apply { isAccessible = true }
        assertEquals(true, onKey.invoke(service, key))
        for (i in 0..100) { idle(); if (service.runner != null) Thread.sleep(30) }
        assertNull(service.runner)
        assertEquals("volume works as usual again", false, onKey.invoke(service, key))
        assertTrue((m.layoutParams as WindowManager.LayoutParams).flags and WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE == 0)
    }

    @Test fun `recording turns touches into steps`() {
        service.show()
        press("Record")
        val r = windows().first { it.javaClass.simpleName == "Recorder" }
        fun send(a: Int, x: Float, y: Float) = r.dispatchTouchEvent(MotionEvent.obtain(0, 0, a, x, y, 0))
        send(MotionEvent.ACTION_DOWN, 50f, 60f); send(MotionEvent.ACTION_UP, 52f, 60f)
        send(MotionEvent.ACTION_DOWN, 50f, 60f); send(MotionEvent.ACTION_UP, 400f, 60f)
        press("Finish recording")
        assertEquals(listOf(Kind.TAP, Kind.SWIPE), store.profile.steps.map { it.kind })
        assertEquals(Spot(400, 60), store.profile.steps[1].to)
        assertFalse(windows().any { it.javaClass.simpleName == "Recorder" })
    }

    @Test fun `the handle folds the controls down to Start`() {
        service.show()
        press("Move or fold the controls")
        assertFalse(windows().flatMap(::all).any { it.isShown && it.contentDescription == "Tap" })
        named("Start")
        press("Move or fold the controls")
        named("Tap")
    }

    @Test fun `the step panel keeps clear of its marker and the controls`() {
        clear(1233, 2742, Spot(700, 300), Spot(700, 2400))
    }

    @Test @Config(sdk = [34], qualifiers = "w914dp-h411dp-land-xxhdpi") fun `the step panel keeps clear in landscape`() {
        clear(2742, 1233, Spot(700, 300), Spot(700, 1000), Spot(2400, 300), Spot(2400, 1000))
    }

    private fun clear(w: Int, h: Int, vararg spots: Spot) {
        for (spot in spots) {
            store.profile = store.profile.copy(steps = listOf(Step.tap(spot)))
            service.show(); press("Step 1"); idle()
            val panel = named("Done").rootView
            fun box(v: View) = (v.layoutParams as WindowManager.LayoutParams).let { p ->
                Rect().also { android.view.Gravity.apply(p.gravity, v.width, v.height, Rect(0, 0, w, h), p.x, p.y, it) }
            }
            for (v in listOf(panel, named("Start").rootView)) assertTrue("${box(v)} is on the screen", Rect(0, 0, w, h).contains(box(v)))
            assertTrue(panel.height > 0)
            assertFalse(Rect.intersects(box(panel), box(marker("Step 1")!!)))
            assertFalse(Rect.intersects(box(panel), box(named("Start").rootView)))
            service.hide()
        }
    }

    @Test fun `closing removes every window`() {
        store.addSteps(listOf(Step.tap(Spot(300, 400))))
        service.show()
        press("Step 1")
        service.hide()
        assertTrue(windows().isEmpty())
    }

    @Test fun `profiles are still there after a restart`() {
        store.addSteps(listOf(Step.tap(Spot(1, 2)).copy(holdMs = 2000)))
        store.add(Profile("Second", maxLoops = 5))
        Store::class.java.getDeclaredField("it").apply { isAccessible = true }.set(null, null)
        assertEquals(listOf("My taps", "Second"), store.profiles.map { it.name })
        assertEquals(5L, store.profile.maxLoops)
        assertEquals(2000L, store.profiles[0].steps[0].holdMs)
    }

    @Test fun `opens desktop profiles and keeps what Android can't do`() {
        val text = """{"format":"clickreel","version":1,"name":"PC","mode":"sequence","steps":[
            {"type":"click","at":null,"button":"right"},{"type":"key","key":"W","press":"down","hold_ms":0},
            {"type":"drag","from":{"x":1,"y":2},"to":{"x":3,"y":4}},{"type":"scroll","at":{"x":5,"y":6},"amount":-2}],
            "stop":{"loops":4,"clicks":null},"vary":{"position_px":3}}"""
        val p = store.read(text)
        assertEquals(listOf(Kind.TAP, Kind.OTHER, Kind.SWIPE, Kind.SCROLL), p.steps.map { it.kind })
        assertEquals(4L, p.maxLoops); assertNull(p.maxClicks)
        val back = p.toJson().getJSONArray("steps")
        assertEquals("right", back.getJSONObject(0).getString("button"))
        assertEquals("W", back.getJSONObject(1).getString("key"))
        val q = store.read("""{"format":"clickreel","version":1,"mode":"quick","quick":{"kind":"hold","hold_ms":900,"at":{"x":7,"y":8}}}""")
        assertEquals(Spot(7, 8), q.steps.single().at); assertEquals(900L, q.steps.single().holdMs)
        for (bad in listOf("", "{}", """{"format":"clickreel","version":9}""", """{"format":"clickreel","version":1,"steps":[{}]}""")) {
            assertThrows(Profile.Companion.Unreadable::class.java) { store.read(bad) }
        }
    }

    @Test fun `screens draw`() = screens("light")
    @Test @Config(sdk = [34], qualifiers = "w411dp-h914dp-night-xxhdpi") fun `screens draw at night`() = screens("dark")

    private fun screens(look: String) {
        store.addSteps(listOf(
            Step.tap(Spot(300, 900)).copy(name = "Charge", holdMs = 2000), Step.tap(Spot(800, 1200)).copy(repeat = 3),
            Step.swipe(Spot(250, 1900), Spot(900, 1600)), Step(Kind.WAIT, delayMs = 1500),
        ))
        store.profile = store.profile.copy(maxLoops = 10, timingPct = 10)
        val a = Robolectric.buildActivity(MainActivity::class.java).setup().get()
        idle()
        val root = a.window.decorView
        draw(root, "main-$look.png")
        service.show(); press("Step 1")
        // Put the separate windows where they would be on the screen.
        val b = Bitmap.createBitmap(1233, 2742, Bitmap.Config.ARGB_8888)
        val g = Canvas(b).apply { drawColor(0xFF6B8FA8.toInt()) }
        for (w in windows()) {
            if (w.rootView === root) continue
            val p = w.layoutParams as WindowManager.LayoutParams
            val at = Rect().also { android.view.Gravity.apply(p.gravity, w.width, w.height, Rect(0, 0, 1233, 2742), p.x, p.y, it) }
            g.save()
            g.translate(at.left.toFloat(), at.top.toFloat())
            w.draw(g)
            g.restore()
        }
        File("build/screens").resolve("controls-$look.png").outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) }
        a.finish()
        ClickService::class.java.getDeclaredMethod("hide").invoke(service)
        // And the first-run view, before permission is given.
        service.onDestroy()
        val first = Robolectric.buildActivity(MainActivity::class.java).setup().get()
        idle()
        draw(first.window.decorView, "first-$look.png")
    }
}
