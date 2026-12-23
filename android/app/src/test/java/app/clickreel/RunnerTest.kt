package app.clickreel

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDateTime
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class RunnerTest {
    /** Stands in for the screen: takes as long as real touches would, and notes when they landed. */
    private class Fake(val refuse: Int = 0) : Fingers {
        class Touch(val down: Double, val ms: Double, val s: Stroke)
        val touches: MutableList<Touch> = Collections.synchronizedList(ArrayList())
        val batches: MutableList<Int> = Collections.synchronizedList(ArrayList())
        private var refused = 0
        private val now get() = System.nanoTime() / 1e6

        override fun play(strokes: List<Stroke>): Boolean {
            if (refused++ < refuse) return false
            for ((a, b) in strokes.zipWithNext()) check(b.start > a.start + a.ms) { "touches overlap" }
            val t = now
            strokes.forEach { touches += Touch(t + it.start, it.ms.toDouble(), it) }
            batches += strokes.size
            Thread.sleep(strokes.last().let { it.start + it.ms } + 3)
            return true
        }
        override fun long(s: Stroke, more: () -> Boolean): Boolean {
            val t = now
            while (now - t < s.ms && more()) Thread.sleep(2)
            touches += Touch(t, now - t, s)
            return true
        }
    }

    private fun go(p: Profile, f: Fake = Fake(), stopAfter: Long? = null): Triple<Runner, Fake, Double> {
        val over = CountDownLatch(1)
        val t = System.nanoTime()
        val r = Runner(p, f) { over.countDown() }
        r.start()
        stopAfter?.let { Thread.sleep(it); r.finish() }
        assertTrue("the run should end", over.await(10, TimeUnit.SECONDS))
        return Triple(r, f, (System.nanoTime() - t) / 1e6)
    }
    private fun tap(x: Int, delay: Long = 50, hold: Long = 10) = Step.tap(Spot(x, 100)).copy(holdMs = hold, delayMs = delay)
    private fun about(want: Double, got: Double, slack: Double = 40.0) =
        assertTrue("wanted about $want, got $got", got > want - 25 && got < want + slack)

    @Test fun `steps run in order, with their repeats, for the loops asked`() {
        val p = Profile(steps = listOf(tap(1), tap(9).copy(enabled = false), tap(2).copy(repeat = 2, gapMs = 20), tap(3)), maxLoops = 3)
        val (r, f) = go(p)
        assertEquals(List(3) { listOf(1, 2, 2, 3) }.flatten(), f.touches.map { it.s.x1.toInt() })
        assertEquals(12L, r.clicks)
        assertEquals(3L, r.loops)
    }

    @Test fun `stops at exactly the number of taps asked`() {
        for (n in listOf(1L, 7L, 23L)) {
            val (r, f) = go(Profile(steps = listOf(tap(1, 5), tap(2, 5)), maxClicks = n))
            assertEquals(n, r.clicks)
            assertEquals(n.toInt(), f.touches.size)
        }
    }

    @Test fun `quick taps are sent together and keep their pace`() {
        val (_, f, took) = go(Profile(steps = listOf(tap(1, delay = 20, hold = 5)), maxClicks = 60))
        assertTrue("batches: ${f.batches}", f.batches.size <= 10)
        about(60 * 25.0, took, 150.0)
    }

    @Test fun `slow taps are not bunched`() {
        val (_, f) = go(Profile(steps = listOf(tap(1, delay = 400)), maxClicks = 3))
        for ((a, b) in f.touches.zipWithNext()) about(410.0, b.down - a.down)
    }

    @Test fun `long holds last as asked and stop at once`() {
        val (_, f) = go(Profile(steps = listOf(tap(1, hold = 700)), maxClicks = 1))
        about(700.0, f.touches[0].ms)
        val (_, g, took) = go(Profile(steps = listOf(tap(1, hold = 60_000))), stopAfter = 300)
        about(300.0, took)
        assertEquals(1, g.touches.size)
    }

    @Test fun `the time limit ends taps, holds and waits`() {
        about(500.0, go(Profile(steps = listOf(tap(1, 10)), maxMs = 500)).third, 60.0)
        about(500.0, go(Profile(steps = listOf(tap(1, hold = 60_000)), maxMs = 500)).third, 60.0)
        about(500.0, go(Profile(steps = listOf(Step(Kind.WAIT, delayMs = 60_000)), maxMs = 500)).third, 60.0)
    }

    @Test fun `steps with no waits at all still don't overlap`() {
        val (r, _) = go(Profile(steps = listOf(tap(1, 0, 1), tap(2, 0, 1)), maxLoops = 40))
        assertEquals(80L, r.clicks)
    }

    @Test fun `carries on after a real finger interrupts, but not forever`() {
        val (r, f) = go(Profile(steps = listOf(tap(1, 10)), maxClicks = 30), Fake(refuse = 1))
        assertTrue(r.problem == null && f.touches.isNotEmpty())
        val (s, _) = go(Profile(steps = listOf(tap(1, 300))), Fake(refuse = Int.MAX_VALUE), stopAfter = 9000)
        assertTrue(s.problem == null || s.problem!!.contains("Accessibility"))
    }

    @Test fun `variation stays in range`() {
        val (_, f) = go(Profile(steps = listOf(Step.tap(Spot(500, 500)).copy(delayMs = 3, holdMs = 10)), maxClicks = 150, positionPx = 10, holdPct = 50))
        assertTrue(f.touches.all { Math.hypot(it.s.x1 - 500.0, it.s.y1 - 500.0) <= 10.01 && it.s.ms in 5..15 })
        assertTrue(f.touches.map { it.s.x1 }.toSet().size > 100)
    }

    @Test fun `a clock time that has passed means tomorrow`() {
        val now = LocalDateTime.of(2026, 1, 1, 12, 0)
        assertEquals(10_000L, Runner.startIn(Profile(startAt = "12:00:10"), now))
        assertEquals(23 * 3_600_000L + 500, Runner.startIn(Profile(startAt = "11:00", startDelayMs = 500), now))
    }
}
