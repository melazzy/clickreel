package app.clickreel

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.ScrollView
import android.widget.Toast
import java.time.LocalTime

/** Profiles, their steps and their settings. */
class MainActivity : Activity() {
    private val store by lazy { Store.get(this) }
    private lateinit var body: LinearLayout
    private val redraw: () -> Unit = { draw() }
    private var removed: Pair<Int, Profile>? = null

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        body = column().apply { setPadding(dp(20), dp(20), dp(20), dp(40)) }
        val scroll = ScrollView(this).apply {
            addView(body)
            setBackgroundColor(getColor(R.color.bg))
            // Android 15 draws apps behind the system bars.
            setOnApplyWindowInsetsListener { v, i ->
                @Suppress("DEPRECATION")
                v.setPadding(i.systemWindowInsetLeft, i.systemWindowInsetTop, i.systemWindowInsetRight, i.systemWindowInsetBottom)
                i
            }
        }
        setContentView(scroll)
    }

    override fun onStart() {
        super.onStart()
        store.watch(redraw)
        ClickService.onChange = { runOnUiThread(redraw) }
        draw()
    }

    override fun onStop() {
        store.unwatch(redraw)
        ClickService.onChange = null
        super.onStop()
    }

    private fun toast(s: String) = Toast.makeText(this, s, Toast.LENGTH_LONG).show()

    private fun draw() {
        body.removeAllViews()
        val service = ClickService.instance
        body.addView(text("Clickreel", 26f, bold = true))
        if (service == null) body.addView(setup().wide(top = dp(16)))
        else {
            val label = if (service.showing) "Hide the controls" else "Show the controls"
            body.addView(button(label, !service.showing) {
                if (service.showing) service.hide()
                else {
                    service.show()
                    moveTaskToBack(true)
                }
            }.wide(top = dp(16)))
            body.addView(text("They float over your game. Add taps there, then press Start. Volume down also stops.", 14f, R.color.muted).wide(top = dp(8)))
        }

        section("Profile")
        body.addView(profileRow().wide(top = dp(8)))
        removed?.let { (i, p) ->
            body.addView(line(
                text("Deleted ${p.name}.", 14f, R.color.muted).grow(),
                button("Undo") {
                    removed = null
                    store.add(p, i)
                },
            ).wide(top = dp(8)))
        }

        section("Steps")
        if (store.profile.steps.isEmpty()) {
            body.addView(text("None yet. Show the controls over your game, then use Tap, Swipe or Record.", 15f, R.color.muted).wide(top = dp(8)))
        }
        store.profile.steps.forEachIndexed { i, s -> body.addView(stepRow(i, s).wide(top = dp(6))) }
        body.addView(button("Add a wait") { store.addSteps(listOf(Step(Kind.WAIT, delayMs = 1000))) }.size(WRAP_CONTENT, WRAP_CONTENT, top = dp(10)))

        val p = store.profile
        section("Start")
        option("After a wait", if (p.startDelayMs > 0) sayMs(p.startDelayMs) else "Off") {
            var ms = 0L
            Form(this, "Wait before starting").time("Wait", p.startDelayMs.takeIf { it > 0 } ?: 3000, 1) { ms = it }
                .show(extra = "Off" to { store.profile = store.profile.copy(startDelayMs = 0) }) {
                    store.profile = store.profile.copy(startDelayMs = ms)
                }
        }
        option("At a time", p.startAt ?: "Off") {
            var t = ""
            val soon = LocalTime.now().plusMinutes(5).withSecond(0).withNano(0).toString()
            Form(this, "Start at a time").words("24-hour time, such as 18:30:00", p.startAt ?: soon) {
                t = it
                if (parseTime(it) == null) "The time needs to look like 18:30:00." else null
            }.show(extra = "Off" to { store.profile = store.profile.copy(startAt = null) }) {
                store.profile = store.profile.copy(startAt = t)
            }
        }

        section("Stop")
        fun count(title: String, label: String, value: Long?, set: (Long?) -> Profile) = option(title, value?.toString() ?: "Off") {
            var n = 0L
            Form(this, title).number(label, value ?: 100, 1..1_000_000_000L) { n = it }
                .show(extra = "Off" to { store.profile = set(null) }) { store.profile = set(n) }
        }
        count("After taps", "Taps", p.maxClicks) { store.profile.copy(maxClicks = it) }
        count("After loops", "Loops", p.maxLoops) { store.profile.copy(maxLoops = it) }
        option("After time", p.maxMs?.let(::sayMs) ?: "Off") {
            var ms = 0L
            Form(this, "Stop after time").time("Time", p.maxMs ?: 60_000, 1) { ms = it }
                .show(extra = "Off" to { store.profile = store.profile.copy(maxMs = null) }) {
                    store.profile = store.profile.copy(maxMs = ms)
                }
        }

        section("Random variation")
        fun vary(title: String, unit: String, value: Int, max: Long, set: (Int) -> Profile) = option(title, "$value $unit") {
            var n = 0L
            Form(this, title).number("Up to ($unit)", value.toLong(), 0..max) { n = it }.show { store.profile = set(n.toInt()) }
        }
        vary("Timing", "%", p.timingPct, 90) { store.profile.copy(timingPct = it) }
        vary("Hold time", "%", p.holdPct, 90) { store.profile.copy(holdPct = it) }
        vary("Position", "px", p.positionPx, 500) { store.profile.copy(positionPx = it) }
    }

    private fun section(title: String) = body.addView(text(title, 17f, bold = true).wide(top = dp(28)))

    private fun option(label: String, value: String, onClick: () -> Unit) {
        val v = line(text(label, 16f).grow(), text(value, 16f, R.color.accent)).apply {
            minimumHeight = dp(52)
            press(0, 8)
            setOnClickListener { onClick() }
        }
        body.addView(v.wide())
        body.addView(View(this).apply { setBackgroundColor(getColor(R.color.line)) }.size(MATCH_PARENT, 1))
    }

    private fun setup(): View {
        val box = column().apply {
            setPadding(dp(16), dp(16), dp(16), dp(16))
            background = shape(getColor(R.color.tint), dp(14))
        }
        box.addView(text("Allow Clickreel to tap", 17f, bold = true))
        box.addView(text("Android calls this an accessibility service. In the next screen, find Clickreel (it may be under Installed or Downloaded apps) and turn it on. Clickreel can tap for you, but can't read your screen.").wide(top = dp(6)))
        box.addView(button("Open Accessibility settings", true) {
            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }.wide(top = dp(14)))
        if (Build.VERSION.SDK_INT >= 33) {
            box.addView(text("Greyed out or “Restricted setting”? Try to turn it on once, then open App info, tap the ⋮ menu and choose Allow restricted settings.", 14f, R.color.muted).wide(top = dp(14)))
            box.addView(button("Open App info") {
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
            }.wide(top = dp(8)))
        }
        return box
    }

    private fun profileRow(): View {
        val name = text(store.profile.name + "  ▾", 16f, bold = true).apply {
            gravity = Gravity.CENTER_VERTICAL
            minHeight = dp(48)
            setPadding(dp(14), 0, dp(14), 0)
            press(getColor(R.color.field), 10)
            setOnClickListener { v ->
                PopupMenu(this@MainActivity, v).apply {
                    store.profiles.forEachIndexed { i, p -> menu.add(0, i, i, p.name) }
                    setOnMenuItemClickListener { m ->
                        store.open(m.itemId)
                        true
                    }
                }.show()
            }
        }
        val more = button("More") {}
        more.setOnClickListener {
            PopupMenu(this, more).apply {
                listOf<Pair<String, () -> Unit>>(
                    "New" to ::newProfile,
                    "Rename" to ::rename,
                    "Duplicate" to { store.add(store.profile) },
                    "Import" to { pick(Intent.ACTION_OPEN_DOCUMENT, IMPORT) },
                    "Export" to { pick(Intent.ACTION_CREATE_DOCUMENT, EXPORT) },
                    "Delete" to {
                        val i = store.current
                        removed = i to store.profile
                        store.remove(i)
                    },
                ).forEach { (label, act) ->
                    menu.add(label).setOnMenuItemClickListener {
                        act()
                        true
                    }
                }
            }.show()
        }
        return line(name.grow(), more.size(WRAP_CONTENT, WRAP_CONTENT, left = dp(8)))
    }

    private fun name(title: String, value: String, use: (String) -> Unit) {
        var n = ""
        Form(this, title).words("Name", value) {
            n = it
            if (it.isEmpty()) "Give it a name." else null
        }.show { use(n) }
    }
    private fun newProfile() = name("New profile", "") { store.add(Profile(it)) }
    private fun rename() = name("Rename profile", store.profile.name) { store.profile = store.profile.copy(name = it) }

    private fun stepRow(i: Int, s: Step): View {
        val dim = !s.enabled || s.kind == Kind.OTHER
        val number = text("${i + 1}", 13f, if (dim) R.color.muted else R.color.on_accent, true).apply {
            gravity = Gravity.CENTER
            background = shape(getColor(if (dim) R.color.field else R.color.accent), dp(14))
        }
        val words = column(text(s.title(), 16f, if (dim) R.color.muted else R.color.text, true))
        s.detail().takeIf { it.isNotEmpty() }?.let { words.addView(text(it, 14f, R.color.muted)) }
        return line(number.size(dp(28), dp(28)), words.size(0, WRAP_CONTENT, 1f, left = dp(12))).apply {
            setPadding(dp(12), dp(10), dp(12), dp(10))
            minimumHeight = dp(56)
            press(getColor(R.color.panel), 10)
            setOnClickListener { stepMenu(i, s) }
        }
    }

    private fun stepMenu(i: Int, s: Step) {
        val acts = ArrayList<Pair<String, () -> Unit>>()
        if (s.kind != Kind.OTHER) acts += "Edit" to { editStep(i, s) }
        if (i > 0) acts += "Move earlier" to { store.moveStep(i, -1) }
        if (i < store.profile.steps.size - 1) acts += "Move later" to { store.moveStep(i, 1) }
        acts += "Duplicate" to { store.profile = store.profile.copy(steps = store.profile.steps.toMutableList().also { it.add(i + 1, s) }) }
        acts += (if (s.enabled) "Turn off" else "Turn on") to { store.setStep(i, s.copy(enabled = !s.enabled)) }
        acts += "Remove" to { store.removeStep(i) }
        AlertDialog.Builder(this).setTitle("Step ${i + 1}")
            .setItems(acts.map { it.first }.toTypedArray()) { _, n -> acts[n].second() }.show()
    }

    private fun editStep(i: Int, s: Step) {
        var n = s
        val f = Form(this, "Step ${i + 1}")
        val px = 0L..20_000L
        s.at?.let { a ->
            val start = if (s.kind == Kind.SWIPE) "Start: " else ""
            f.number("${start}across (px)", a.x.toLong(), px) { v -> n = n.copy(at = n.at!!.copy(x = v.toInt())) }
            f.number("${start}down (px)", a.y.toLong(), px) { v -> n = n.copy(at = n.at!!.copy(y = v.toInt())) }
        }
        s.to?.let { t ->
            f.number("End: across (px)", t.x.toLong(), px) { v -> n = n.copy(to = n.to!!.copy(x = v.toInt())) }
            f.number("End: down (px)", t.y.toLong(), px) { v -> n = n.copy(to = n.to!!.copy(y = v.toInt())) }
        }
        if (s.kind == Kind.SCROLL) f.number("Notches (minus scrolls up)", s.amount.toLong(), -1000L..1000L) { v -> n = n.copy(amount = v.toInt()) }
        if (s.kind != Kind.WAIT) {
            f.time(if (s.kind == Kind.TAP) "Hold for" else "Take", s.holdMs, 1) { v -> n = n.copy(holdMs = v) }
            f.number("Repeat", s.repeat.toLong(), 1..1_000_000L) { v -> n = n.copy(repeat = v.toInt()) }
            f.time("Between repeats", s.gapMs, 0) { v -> n = n.copy(gapMs = v) }
        }
        f.time(if (s.kind == Kind.WAIT) "Wait" else "Then wait", s.delayMs, 0) { v -> n = n.copy(delayMs = v) }
        f.words("Name (optional)", s.name) { n = n.copy(name = it); null }
        f.show { store.setStep(i, n) }
    }

    private fun pick(action: String, code: Int) {
        val i = Intent(action).addCategory(Intent.CATEGORY_OPENABLE)
        if (code == EXPORT) i.setType("application/json").putExtra(Intent.EXTRA_TITLE, store.profile.name.replace(Regex("[^\\w \\-]"), "_") + ".json")
        // Some file apps don't know JSON, so show everything and check after.
        else i.type = "*/*"
        @Suppress("DEPRECATION") startActivityForResult(i, code)
    }

    @Deprecated("The replacement needs a library this app does without")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        val uri = data?.data ?: return
        if (result != RESULT_OK) return
        try {
            if (code == EXPORT) {
                contentResolver.openOutputStream(uri, "wt")!!.use { it.write(store.profile.toJson().toString(2).toByteArray()) }
                toast("Exported.")
            } else {
                val text = contentResolver.openInputStream(uri)!!.use { it.readBytes().decodeToString() }
                val p = store.read(text)
                store.add(p)
                val skipped = p.steps.count { it.kind == Kind.OTHER }
                toast("Imported. Check the positions fit this screen." + if (skipped > 0) " $skipped computer-only steps will be skipped." else "")
            }
        } catch (e: Profile.Companion.Unreadable) {
            toast(e.message!!)
        } catch (e: java.io.IOException) {
            toast("Couldn't use that file.")
        }
    }

    private companion object {
        const val IMPORT = 1
        const val EXPORT = 2
    }
}
