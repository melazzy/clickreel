package app.clickreel

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.time.LocalTime

/** The same file format as the desktop app; see docs/profile-format.md. */
const val FORMAT = "clickreel"
const val VERSION = 1
const val MAX_MS = 7L * 24 * 3600 * 1000

data class Spot(val x: Int, val y: Int)

enum class Kind { TAP, SWIPE, SCROLL, WAIT, /** Keyboard steps and the like, kept but not run. */ OTHER }

data class Step(
    val kind: Kind,
    val at: Spot? = null,
    val to: Spot? = null,
    val holdMs: Long = 30,
    /** Wheel notches; positive scrolls down. */
    val amount: Int = 3,
    val name: String = "",
    val enabled: Boolean = true,
    val repeat: Int = 1,
    val gapMs: Long = 100,
    val delayMs: Long = 200,
    /** What the file said, so saving keeps details Android has no use for. */
    val raw: String = "{}",
) {
    fun toJson(): JSONObject {
        val o = JSONObject(raw)
        when (kind) {
            Kind.TAP -> o.put("type", "click").put("at", at.json()).put("hold_ms", holdMs)
            Kind.SWIPE -> o.put("type", "drag").put("from", at.json()).put("to", to.json()).put("duration_ms", holdMs)
            Kind.SCROLL -> o.put("type", "scroll").put("at", at.json()).put("amount", amount).put("duration_ms", holdMs)
            Kind.WAIT -> o.put("type", "wait")
            Kind.OTHER -> {}
        }
        return o.put("name", name).put("enabled", enabled).put("repeat", repeat)
            .put("gap_ms", gapMs).put("delay_ms", delayMs)
    }

    companion object {
        fun tap(at: Spot) = Step(Kind.TAP, at)
        fun swipe(from: Spot, to: Spot) = Step(Kind.SWIPE, from, to, holdMs = 400)

        fun fromJson(o: JSONObject): Step {
            val type = o.getString("type")
            // Holding one thing down while other steps run isn't possible here.
            val half = o.optString("press", "tap") != "tap"
            val kind = when {
                half -> Kind.OTHER
                type == "click" -> Kind.TAP
                type == "drag" -> Kind.SWIPE
                type == "scroll" -> Kind.SCROLL
                type == "wait" -> Kind.WAIT
                else -> Kind.OTHER
            }
            val swipe = kind == Kind.SWIPE
            return Step(
                kind,
                at = if (swipe) o.getJSONObject("from").spot() else o.optJSONObject("at")?.spot(),
                to = if (swipe) o.getJSONObject("to").spot() else null,
                holdMs = when (kind) {
                    Kind.SWIPE -> o.optLong("duration_ms", 400)
                    Kind.SCROLL -> o.optLong("duration_ms", 200)
                    else -> o.optLong("hold_ms", 30)
                }.coerceIn(1, MAX_MS),
                amount = o.optInt("amount", 3).coerceIn(-1000, 1000),
                name = o.optString("name", ""),
                enabled = o.optBoolean("enabled", true),
                repeat = o.optInt("repeat", 1).coerceAtLeast(1),
                gapMs = o.optLong("gap_ms", 100).coerceIn(0, MAX_MS),
                delayMs = o.optLong("delay_ms", 200).coerceIn(0, MAX_MS),
                raw = o.toString(),
            )
        }
    }
}

private fun Spot?.json(): Any = if (this == null) JSONObject.NULL else JSONObject().put("x", x).put("y", y)
private fun JSONObject.spot() = Spot(getInt("x"), getInt("y"))
private fun JSONObject.limit(k: String): Long? = if (isNull(k)) null else optLong(k).takeIf { it > 0 }

data class Profile(
    val name: String = "My taps",
    val steps: List<Step> = emptyList(),
    val startDelayMs: Long = 0,
    /** Local time as HH:MM:SS. */
    val startAt: String? = null,
    val maxClicks: Long? = null,
    val maxLoops: Long? = null,
    val maxMs: Long? = null,
    val timingPct: Int = 0,
    val holdPct: Int = 0,
    val positionPx: Int = 0,
) {
    fun toJson(): JSONObject = JSONObject()
        .put("format", FORMAT).put("version", VERSION).put("name", name).put("made_on", "android").put("mode", "sequence")
        .put("steps", JSONArray(steps.map { it.toJson() }))
        .put("start", JSONObject().put("delay_ms", startDelayMs).put("at_time", startAt ?: JSONObject.NULL))
        .put(
            "stop",
            JSONObject().put("clicks", maxClicks ?: JSONObject.NULL).put("loops", maxLoops ?: JSONObject.NULL)
                .put("after_ms", maxMs ?: JSONObject.NULL),
        )
        .put("vary", JSONObject().put("timing_pct", timingPct).put("hold_pct", holdPct).put("position_px", positionPx))

    companion object {
        class Unreadable(message: String) : Exception(message)

        /** Reads a profile file. [centre] stands in for "at the pointer", which a phone doesn't have. */
        fun fromJson(text: String, centre: Spot): Profile {
            val o = try {
                JSONObject(text)
            } catch (_: JSONException) {
                throw Unreadable("This file isn't a Clickreel profile.")
            }
            if (o.optString("format") != FORMAT) throw Unreadable("This file isn't a Clickreel profile.")
            if (o.optInt("version") > VERSION) {
                throw Unreadable("This profile was made by a newer version of Clickreel. Update the app to open it.")
            }
            try {
                val list = o.optJSONArray("steps") ?: JSONArray()
                var steps = (0 until list.length()).map { Step.fromJson(list.getJSONObject(it)) }
                if (o.optString("mode") == "quick") steps = listOf(quick(o.optJSONObject("quick") ?: JSONObject()))
                val start = o.optJSONObject("start") ?: JSONObject()
                val stop = o.optJSONObject("stop") ?: JSONObject()
                val vary = o.optJSONObject("vary") ?: JSONObject()
                return Profile(
                    name = o.optString("name").ifBlank { "Untitled" },
                    steps = steps.map {
                        if (it.at == null && (it.kind == Kind.TAP || it.kind == Kind.SCROLL)) it.copy(at = centre) else it
                    },
                    startDelayMs = start.optLong("delay_ms").coerceIn(0, MAX_MS),
                    startAt = if (start.isNull("at_time")) null else start.optString("at_time").takeIf { parseTime(it) != null },
                    maxClicks = stop.limit("clicks"),
                    maxLoops = stop.limit("loops"),
                    maxMs = stop.limit("after_ms"),
                    timingPct = vary.optInt("timing_pct").coerceIn(0, 90),
                    holdPct = vary.optInt("hold_pct").coerceIn(0, 90),
                    positionPx = vary.optInt("position_px").coerceIn(0, 500),
                )
            } catch (_: JSONException) {
                throw Unreadable("Part of this profile couldn't be read.")
            }
        }

        private fun quick(q: JSONObject): Step {
            val tap = Step(Kind.TAP, q.optJSONObject("at")?.spot())
            return when (q.optString("kind", "single")) {
                "hold" -> tap.copy(
                    holdMs = if (q.optBoolean("hold_forever")) MAX_MS else q.optLong("hold_ms", 2000).coerceIn(1, MAX_MS),
                    delayMs = q.optLong("hold_gap_ms", 200).coerceIn(0, MAX_MS),
                )
                else -> {
                    val every = q.optLong("interval_ms", 100).coerceIn(1, MAX_MS)
                    val press = (every / 2).coerceIn(1, 20)
                    val double = q.optString("kind") == "double"
                    tap.copy(holdMs = press, delayMs = every - press, repeat = if (double) 2 else 1, gapMs = 50)
                }
            }
        }
    }
}

fun parseTime(s: String): LocalTime? = runCatching { LocalTime.parse(s.trim()) }.getOrNull()

/** "250 ms", "2 s", "1.5 min". */
fun sayMs(ms: Long): String {
    fun n(v: Double) = "%.3f".format(java.util.Locale.ROOT, v).trimEnd('0').trimEnd('.')
    return when {
        ms < 1000 -> "$ms ms"
        ms < 60_000 || (ms < 3_600_000 && ms % 6000 != 0L) -> "${n(ms / 1e3)} s"
        ms < 3_600_000 -> "${n(ms / 6e4)} min"
        else -> "${n(ms / 3.6e6)} h"
    }
}

fun Step.title(): String {
    val what = when (kind) {
        Kind.TAP -> if (holdMs >= 300) "Hold for ${sayMs(holdMs)}" else "Tap"
        Kind.SWIPE -> "Swipe"
        Kind.SCROLL -> if (amount < 0) "Scroll up" else "Scroll down"
        Kind.WAIT -> "Wait ${sayMs(delayMs)}"
        Kind.OTHER -> "Computer only, skipped here"
    }
    return (if (name.isBlank()) what else "$name: $what") + if (repeat > 1) " × $repeat" else ""
}

fun Step.detail(): String = listOfNotNull(
    at?.let { a -> "${a.x}, ${a.y}" + (to?.let { " to ${it.x}, ${it.y}" } ?: "") },
    if (kind != Kind.WAIT && delayMs > 0) "then wait ${sayMs(delayMs)}" else null,
).joinToString(", ").replaceFirstChar { it.uppercase() }
