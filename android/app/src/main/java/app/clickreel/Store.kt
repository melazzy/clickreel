package app.clickreel

import android.content.Context
import android.util.AtomicFile
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** The saved profiles. Used only from the main thread. */
class Store private constructor(context: Context) {
    private val file = AtomicFile(File(context.filesDir, "library.json"))
    private val screen = context.resources.displayMetrics.let { Spot(it.widthPixels / 2, it.heightPixels / 2) }
    private val watchers = ArrayList<() -> Unit>()

    val profiles = ArrayList<Profile>()
    var current = 0
        private set

    init {
        runCatching {
            val o = JSONObject(file.readFully().decodeToString())
            val list = o.getJSONArray("profiles")
            for (i in 0 until list.length()) profiles += read(list.getJSONObject(i).toString())
            current = o.optInt("current")
        }
        if (profiles.isEmpty()) profiles += Profile()
        current = current.coerceIn(profiles.indices)
    }

    fun read(text: String) = Profile.fromJson(text, screen)

    var profile: Profile
        get() = profiles[current]
        set(p) {
            profiles[current] = p
            changed()
        }

    fun open(i: Int) {
        current = i.coerceIn(profiles.indices)
        changed()
    }

    fun add(p: Profile, at: Int = profiles.size) {
        var name = p.name
        var n = 2
        while (profiles.any { it.name == name }) name = "${p.name} ${n++}"
        profiles.add(at.coerceIn(0, profiles.size), p.copy(name = name))
        open(at)
    }

    fun remove(i: Int): Profile {
        val gone = profiles.removeAt(i)
        if (profiles.isEmpty()) profiles += Profile()
        open(if (current > i) current - 1 else current)
        return gone
    }

    fun setStep(i: Int, s: Step) {
        if (i in profile.steps.indices) profile = profile.copy(steps = profile.steps.toMutableList().also { it[i] = s })
    }
    fun addSteps(s: List<Step>) {
        profile = profile.copy(steps = profile.steps + s)
    }
    fun removeStep(i: Int) {
        profile = profile.copy(steps = profile.steps.filterIndexed { n, _ -> n != i })
    }
    fun moveStep(i: Int, by: Int) {
        val to = i + by
        if (i !in profile.steps.indices || to !in profile.steps.indices) return
        profile = profile.copy(steps = profile.steps.toMutableList().also { it.add(to, it.removeAt(i)) })
    }

    fun watch(w: () -> Unit) { watchers += w }
    fun unwatch(w: () -> Unit) { watchers -= w }

    private fun changed() {
        val o = JSONObject().put("current", current).put("profiles", JSONArray(profiles.map { it.toJson() }))
        val out = file.startWrite()
        try {
            out.write(o.toString().toByteArray())
            file.finishWrite(out)
        } catch (e: java.io.IOException) {
            file.failWrite(out)
        }
        watchers.toList().forEach { it() }
    }

    companion object {
        private var it: Store? = null
        fun get(c: Context): Store = it ?: Store(c.applicationContext).also { s -> it = s }
    }
}
