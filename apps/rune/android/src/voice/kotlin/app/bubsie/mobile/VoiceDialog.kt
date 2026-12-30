package app.bubsie.mobile

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.ViewCompat
import kotlin.math.roundToInt

@SuppressLint("SetTextI18n")
internal abstract class VoiceDialog(
    private val activity: Activity,
    night: Boolean,
    heading: String,
) : Dialog(activity) {
    private val dark = night || (activity.resources.configuration.uiMode and
        Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES)
    protected val colors = if (dark) WidgetCore.design.dark else WidgetCore.design.light
    protected val font = Typeface.createFromAsset(activity.assets, "fonts/PlusJakartaSans.ttf")
    protected val body = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(dp(20), dp(18), dp(20), dp(12))
    }
    protected val scroll = ScrollView(context).apply { addView(body) }
    protected val title = label(heading, 30, colors.text).apply {
        typeface = Typeface.createFromAsset(activity.assets, "fonts/InstrumentSerif-Regular.ttf")
        ViewCompat.setAccessibilityHeading(this, true)
    }
    protected val close = button("Close", quiet = true) { cancel() }

    init {
        setTitle(heading)
        window?.setBackgroundDrawable(rounded(colors.surface, 24))
        body.addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(title, LinearLayout.LayoutParams(0, -2, 1f))
            addView(close)
        })
        setContentView(scroll)
    }

    override fun onStart() {
        super.onStart()
        window?.setLayout(minOf(dp(440), activity.resources.displayMetrics.widthPixels - dp(32)), -2)
    }

    protected fun dp(size: Int) = (size * activity.resources.displayMetrics.density).roundToInt()
    protected fun spaced(top: Int) = LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(top) }
    protected fun rounded(fill: Int, radius: Int = 14) = GradientDrawable().apply {
        setColor(fill)
        cornerRadius = dp(radius).toFloat()
    }

    protected fun label(message: String, size: Int = 14, color: Int = colors.muted) = TextView(context).apply {
        typeface = font
        textSize = size.toFloat()
        text = message
        setTextColor(color)
        setLineSpacing(dp(2).toFloat(), 1f)
    }

    protected fun button(
        name: String,
        primary: Boolean = false,
        quiet: Boolean = false,
        click: () -> Unit,
    ) = Button(context).apply {
        text = name
        isAllCaps = false
        typeface = Typeface.create(font, Typeface.BOLD)
        textSize = 15f
        minHeight = dp(48)
        minWidth = dp(48)
        setPadding(dp(10), dp(8), dp(10), dp(8))
        val foreground = if (primary && !dark) colors.onPrimary else colors.text
        setTextColor(foreground)
        val fill = when {
            quiet -> Color.TRANSPARENT
            !primary -> colors.raised
            dark -> colors.border
            else -> colors.primary
        }
        val ripple = ColorStateList.valueOf((foreground and 0x00ffffff) or 0x24000000)
        stateListAnimator = null
        background = RippleDrawable(ripple, rounded(fill), rounded(Color.WHITE))
        setOnClickListener { click() }
    }
}
