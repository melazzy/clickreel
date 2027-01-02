package app.clickreel

import android.app.AlertDialog
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.Spinner
import android.widget.TextView
import kotlin.math.roundToInt
import kotlin.math.roundToLong

fun Context.dp(v: Number) = (v.toFloat() * resources.displayMetrics.density).roundToInt()

fun shape(color: Int, radius: Number, line: Int = 0) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = radius.toFloat()
    if (line != 0) setStroke(2, line)
}

fun View.press(color: Int, radiusDp: Number, line: Int = 0) {
    val r = context.dp(radiusDp)
    val ripple = ColorStateList.valueOf(context.getColor(R.color.text) and 0x22FFFFFF)
    background = RippleDrawable(ripple, shape(color, r, line), shape(-1, r))
}

val medium: Typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)

fun Context.text(s: CharSequence, size: Float = 15f, color: Int = R.color.text, bold: Boolean = false) = TextView(this).apply {
    text = s
    textSize = size
    setTextColor(getColor(color))
    if (bold) typeface = medium
}

fun Context.column(vararg kids: View) = LinearLayout(this).apply {
    orientation = LinearLayout.VERTICAL
    kids.forEach { addView(it) }
}
fun Context.line(vararg kids: View) = LinearLayout(this).apply {
    gravity = Gravity.CENTER_VERTICAL
    kids.forEach { addView(it) }
}

fun <V : View> V.size(w: Int, h: Int, weight: Float = 0f, left: Int = 0, top: Int = 0): V = apply {
    layoutParams = LinearLayout.LayoutParams(w, h, weight).apply {
        marginStart = left
        topMargin = top
    }
}
fun <V : View> V.grow(): V = size(0, WRAP_CONTENT, 1f)
fun <V : View> V.wide(top: Int = 0): V = size(MATCH_PARENT, WRAP_CONTENT, top = top)

fun Context.button(label: String, main: Boolean = false, onClick: () -> Unit) =
    text(label, 15f, if (main) R.color.on_accent else R.color.text, true).apply {
        gravity = Gravity.CENTER
        minHeight = dp(48)
        setPadding(dp(18), dp(8), dp(18), dp(8))
        press(getColor(if (main) R.color.accent else R.color.field), 10)
        setOnClickListener { onClick() }
        accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                info.className = "android.widget.Button"
            }
        }
    }

fun Context.picture(icon: Int, color: Int) = ImageView(this).apply {
    setImageResource(icon)
    setColorFilter(getColor(color))
}

/** The picture for each kind of step. */
fun Kind.icon() = when (this) {
    Kind.TAP -> R.drawable.ic_tap
    Kind.SWIPE -> R.drawable.ic_swipe
    Kind.SCROLL -> R.drawable.ic_scroll
    Kind.WAIT -> R.drawable.ic_wait
    Kind.OTHER -> R.drawable.ic_key
}

/** A dialog built from labelled fields. [onSave] returns a complaint, or null when all is well. */
class Form(private val c: Context, private val title: String) {
    private val body = c.column().apply { setPadding(c.dp(24), c.dp(8), c.dp(24), 0) }
    private val readers = ArrayList<() -> String?>()

    private fun edit(value: String, type: Int) = EditText(c).apply {
        setText(value)
        inputType = type
        setSelectAllOnFocus(true)
        textSize = 16f
    }
    private fun label(s: String) = c.text(s, 13f, R.color.muted).wide(top = c.dp(10))

    fun words(label: String, value: String, set: (String) -> String?) = apply {
        val e = edit(value, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES)
        body.addView(label(label))
        body.addView(e.wide())
        readers += { set(e.text.toString().trim()) }
    }

    fun number(label: String, value: Long, range: LongRange, set: (Long) -> Unit) = apply {
        val signed = if (range.first < 0) InputType.TYPE_NUMBER_FLAG_SIGNED else 0
        val e = edit(value.toString(), InputType.TYPE_CLASS_NUMBER or signed)
        body.addView(label(label))
        body.addView(e.wide())
        readers += {
            val n = e.text.toString().toLongOrNull()
            if (n == null || n !in range) "$label must be from ${range.first} to ${range.last}." else { set(n); null }
        }
    }

    fun time(label: String, value: Long, least: Long, set: (Long) -> Unit) = apply {
        val units = listOf("ms" to 1L, "seconds" to 1000L, "minutes" to 60_000L)
        val u = if (value < 1000) 0 else if (value < 60_000 || value % 6000 != 0L) 1 else 2
        val shown = "%.3f".format(java.util.Locale.ROOT, value.toDouble() / units[u].second).trimEnd('0').trimEnd('.')
        val e = edit(shown, InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL)
        val s = Spinner(c).apply {
            adapter = ArrayAdapter(c, android.R.layout.simple_spinner_dropdown_item, units.map { it.first })
            setSelection(u)
        }
        body.addView(label(label))
        body.addView(c.line(e.grow(), s.size(WRAP_CONTENT, c.dp(48))).wide())
        readers += {
            val ms = e.text.toString().toDoubleOrNull()?.let { (it * units[s.selectedItemPosition].second).roundToLong() }
            if (ms == null || ms !in least..MAX_MS) "$label needs a longer or shorter time." else { set(ms); null }
        }
    }

    fun show(save: String = "Save", extra: Pair<String, () -> Unit>? = null, onSave: () -> Unit) {
        val scroll = android.widget.ScrollView(c).apply { addView(body) }
        val b = AlertDialog.Builder(c).setTitle(title).setView(scroll)
            .setPositiveButton(save, null).setNegativeButton("Cancel", null)
        extra?.let { (t, f) -> b.setNeutralButton(t) { _, _ -> f() } }
        val d = b.show()
        // Set here so a mistake can keep the dialog open.
        d.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            val wrong = readers.firstNotNullOfOrNull { it() }
            if (wrong == null) {
                onSave()
                d.dismiss()
            } else {
                android.widget.Toast.makeText(c, wrong, android.widget.Toast.LENGTH_LONG).show()
            }
        }
    }
}

