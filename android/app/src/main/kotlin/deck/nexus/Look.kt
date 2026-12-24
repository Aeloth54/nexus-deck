package deck.nexus

import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import java.util.Locale

/** The same colors as the dashboard (`ui/src/app.css`). */
object Look {
    const val BG = 0xFF0A0C10.toInt()
    const val S1 = 0xFF13161C.toInt()
    const val S2 = 0xFF1B1F27.toInt()
    const val S3 = 0xFF262B35.toInt()
    const val TEXT = 0xFFE8EBF0.toInt()
    const val DIM = 0xFF929BAB.toInt()
    const val BLUE = 0xFF6FB4F8.toInt()
    const val GOLD = 0xFFDCB86F.toInt()
}

fun Context.dp(n: Int) = (n * resources.displayMetrics.density).toInt()

fun Context.shape(color: Int, border: Int? = null) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = dp(10).toFloat()
    border?.let { setStroke(dp(2), it) }
}

fun Context.text(words: String, size: Float = 15f, color: Int = Look.TEXT, bold: Boolean = false) =
    TextView(this).apply {
        text = words
        textSize = size
        setTextColor(color)
        if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }

fun Context.button(words: String, main: Boolean = false, border: Int? = null, tap: () -> Unit) =
    Button(this, null, 0, 0).apply {
        text = words
        textSize = 15f
        gravity = Gravity.CENTER
        isAllCaps = false
        minHeight = dp(48)
        setPadding(dp(18), 0, dp(18), 0)
        setTextColor(if (main) Look.BG else Look.TEXT)
        background = RippleDrawable(
            ColorStateList.valueOf(0x33FFFFFF),
            shape(if (main) Look.BLUE else Look.S3, border),
            null,
        )
        isClickable = true
        isFocusable = true
        setOnClickListener { tap() }
    }

fun Context.line(vararg views: View, gap: Int = 10) = LinearLayout(this).apply {
    gravity = Gravity.CENTER_VERTICAL
    views.forEachIndexed { i, view -> put(view, left = if (i > 0) gap else 0) }
}

/** Adds a view; `weight` makes it take the space that is left. */
fun LinearLayout.put(view: View, left: Int = 0, top: Int = 0, width: Int = WRAP_CONTENT, weight: Float = 0f) {
    val place = (view.layoutParams as? LinearLayout.LayoutParams)
        ?: LinearLayout.LayoutParams(if (weight > 0) 0 else width, WRAP_CONTENT, weight)
    place.leftMargin = context.dp(left)
    place.topMargin = context.dp(top)
    addView(view, place)
}

/** The language chosen on the PC, so that app and dashboard match; the phone's one until it's known. */
fun Context.inPcLanguage(): Context {
    val language = getSharedPreferences("nexus", Context.MODE_PRIVATE).getString("language", null) ?: return this
    return createConfigurationContext(Configuration().apply {
        // 0 leaves the phone's text size.
        fontScale = 0f
        setLocale(Locale.forLanguageTag(language))
    })
}
