package app.clickreel

import java.time.Duration
import java.time.LocalDateTime
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToLong
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.random.Random

/** One finger touch: where it goes and when, in milliseconds from the start of its batch. */
data class Stroke(val x1: Float, val y1: Float, val x2: Float, val y2: Float, val start: Long, val ms: Long)

/** Sends touches to the screen. Every call waits until its touches are over. */
interface Fingers {
    /** False if the touches were cut short, which Android does when a real finger lands. */
    fun play(strokes: List<Stroke>): Boolean

    /** One long touch in pieces, so it can be let go early. [more] is false when it's time to. */
    fun long(s: Stroke, more: () -> Boolean): Boolean
}

/**
 * Carries out a profile on its own thread.
 *
 * Handing a gesture to Android and hearing back takes several milliseconds, so
 * touches that follow each other closely are planned ahead and sent as one batch.
 */
class Runner(private val p: Profile, private val fingers: Fingers, private val done: (Runner) -> Unit) :
    Thread("clickreel-run") {

    @Volatile var clicks = 0L; private set
    @Volatile var loops = 0L; private set
    @Volatile var step = -1; private set
    /** On the [System.nanoTime] clock. Until then the run is counting down. */
    @Volatile var beginsAt = Long.MAX_VALUE; private set
    @Volatile var problem: String? = null; private set

    @Volatile private var stopped = false
    private val lock = ReentrantLock()
    private val wake = lock.newCondition()

    private object Done : Throwable() { private fun readResolve(): Any = Done }

    private var deadline = Long.MAX_VALUE
    private val batch = ArrayList<Stroke>()
    private var batchClicks = 0
    /** When the batch being planned starts, and how far into it the plan has got (ms). */
    private var base = 0L
    private var at = 0L
    private var failures = 0

    fun finish() {
        stopped = true
        lock.withLock { wake.signalAll() }
    }

    override fun run() {
        try {
            val now = System.nanoTime()
            beginsAt = now + startIn(p, LocalDateTime.now()) * MS
            waitUntil(beginsAt)
            deadline = p.maxMs?.let { beginsAt + it * MS } ?: Long.MAX_VALUE
            base = System.nanoTime()
            while (true) {
                val planned = at + (base - beginsAt) / MS
                for ((i, s) in p.steps.withIndex()) {
                    if (!s.enabled || s.kind == Kind.OTHER) continue
                    repeat(s.repeat) { n ->
                        if (n > 0) pause(vary(s.gapMs, p.timingPct))
                        act(i, s)
                    }
                    pause(vary(s.delayMs, p.timingPct))
                }
                // Steps without any time at all still take a moment per loop.
                if (at + (base - beginsAt) / MS == planned) pause(1)
                if (p.maxLoops != null && loops + pendingLoops + 1 >= p.maxLoops) {
                    flush()
                    loops++
                    throw Done
                }
                pendingLoops++
            }
        } catch (_: Done) {
        } finally {
            step = -1
            done(this)
        }
    }

    /** Loops planned but not yet played. */
    private var pendingLoops = 0L

    private fun act(i: Int, s: Step) {
        val a = s.at ?: Spot(0, 0)
        val hold = max(1, vary(s.holdMs, p.holdPct))
        when (s.kind) {
            Kind.TAP -> spot(a).let { (x, y) -> touch(i, Stroke(x, y, x, y, 0, hold), true) }
            Kind.SWIPE -> {
                val (x, y) = spot(a)
                val (tx, ty) = spot(s.to ?: a)
                touch(i, Stroke(x, y, tx, ty, 0, hold), true)
            }
            Kind.SCROLL -> {
                // Scrolling down means the finger moves up.
                val (x, y) = spot(a)
                touch(i, Stroke(x, y, x, max(0f, y - s.amount * SCROLL_PX), 0, max(hold, 50)), false)
            }
            Kind.WAIT, Kind.OTHER -> {}
        }
    }

    private fun touch(i: Int, s: Stroke, counts: Boolean) {
        if (s.ms > LONG_MS) {
            flush()
            step = i
            val end = min(deadline, System.nanoTime() + s.ms * MS)
            val ok = fingers.long(s) { !stopped && System.nanoTime() < end }
            base = System.nanoTime()
            after(ok, if (counts) 1 else 0)
            return
        }
        if (batch.isNotEmpty() && (at + s.ms > BATCH_MS || batch.size >= MAX_STROKES)) flush()
        if (base + at * MS >= deadline) flush() // waits for the limit, then ends the run
        batch.add(s.copy(start = at))
        if (batch.size == 1) step = i
        at += s.ms
        if (counts) batchClicks++
        // Never plan past the last click allowed.
        if (p.maxClicks != null && clicks + batchClicks >= p.maxClicks) flush()
    }

    private fun pause(ms: Long) {
        // Touches in one gesture need a gap, or they merge into one.
        at += if (batch.isEmpty()) ms else max(1, ms)
        if (at > BATCH_MS) flush()
    }

    /** Plays what has been planned and waits out the pause that follows it. */
    private fun flush() {
        val until = base + at * MS
        if (batch.isNotEmpty()) {
            // The first touch may be planned for later than the batch's start.
            val first = batch[0].start
            waitUntil(base + first * MS)
            val ok = fingers.play(batch.map { it.copy(start = it.start - first) })
            val n = batchClicks
            batch.clear()
            batchClicks = 0
            loops += pendingLoops
            pendingLoops = 0
            after(ok, n)
        } else {
            loops += pendingLoops
            pendingLoops = 0
        }
        waitUntil(min(until, deadline))
        if (System.nanoTime() >= deadline) throw Done
        base = max(until, System.nanoTime() - CATCH_UP)
        at = 0
    }

    private fun after(ok: Boolean, n: Int) {
        clicks += n
        if (stopped || p.maxClicks != null && clicks >= p.maxClicks || System.nanoTime() >= deadline) throw Done
        if (ok) {
            failures = 0
        } else if (++failures > 50) {
            problem = "Android keeps refusing the taps. Turn Clickreel off and on again in Accessibility."
            throw Done
        } else {
            // A real finger is on the screen; give it a moment.
            waitUntil(System.nanoTime() + 100 * MS)
        }
    }

    private fun waitUntil(t: Long) {
        lock.withLock {
            while (!stopped) {
                val left = t - System.nanoTime()
                if (left <= 0) return
                wake.await(left, TimeUnit.NANOSECONDS)
            }
        }
        throw Done
    }

    private fun vary(ms: Long, pct: Int): Long =
        if (pct == 0) ms else (ms * (1 + Random.nextDouble(-1.0, 1.0) * pct / 100)).roundToLong().coerceAtLeast(0)

    private fun spot(s: Spot): Pair<Float, Float> {
        val a = Random.nextDouble(2 * PI)
        val d = sqrt(Random.nextDouble()) * p.positionPx
        return max(0f, (s.x + cos(a) * d).toFloat()) to max(0f, (s.y + sin(a) * d).toFloat())
    }

    companion object {
        private const val MS = 1_000_000L
        /** Longest stretch planned ahead. Also the longest it can take to stop. */
        const val BATCH_MS = 250L
        /** Android allows more, but fewer keeps stopping quick. */
        const val MAX_STROKES = 10
        /** Touches longer than this are sent in pieces. */
        const val LONG_MS = 250L
        const val SCROLL_PX = 120f
        private const val CATCH_UP = 20 * MS

        /** Milliseconds until the run should begin: the clock time if set, then the delay. */
        fun startIn(p: Profile, now: LocalDateTime): Long {
            val until = p.startAt?.let(::parseTime)?.let { t ->
                var d = now.toLocalDate().atTime(t)
                if (!d.isAfter(now)) d = d.plusDays(1)
                Duration.between(now, d).toMillis()
            } ?: 0
            return until + p.startDelayMs
        }
    }
}
