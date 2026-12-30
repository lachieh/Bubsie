package app.bubsie.mobile

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.content.res.Configuration
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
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
    private val title = label(heading, 30, colors.text).apply {
        typeface = Typeface.createFromAsset(activity.assets, "fonts/InstrumentSerif-Regular.ttf")
    }

    init {
        setTitle(heading)
        window?.setBackgroundDrawable(rounded(colors.surface, 24))
        body.addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(title, LinearLayout.LayoutParams(0, -2, 1f))
            addView(button("Close") { dismiss() })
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

    protected fun button(name: String, primary: Boolean = false, click: () -> Unit) = Button(context).apply {
        text = name
        isAllCaps = false
        typeface = font
        textSize = 15f
        minHeight = dp(48)
        setPadding(dp(10), 0, dp(10), 0)
        setTextColor(if (primary && !dark) colors.onPrimary else colors.text)
        background = rounded(if (primary && !dark) colors.primary else if (primary) colors.line else colors.raised)
        setOnClickListener { click() }
    }
}
