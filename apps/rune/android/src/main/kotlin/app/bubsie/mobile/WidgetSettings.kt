package app.bubsie.mobile

import android.annotation.SuppressLint
import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Android 12 opens this from the widget's menu, older versions on placement. */
class WidgetSettings : Activity() {
    private var id = AppWidgetManager.INVALID_APPWIDGET_ID
    private lateinit var view: WidgetView
    private lateinit var style: Style

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
        // Leaving without saving must not place the widget on older Android, and changes nothing on newer.
        setResult(RESULT_CANCELED, result())
        val widget = HomeWidgets.owner(this, id) ?: return finish()
        view = HomeWidgets.view(this, locked())
        style = state?.run { Style(getBoolean(BACKDROP), getBoolean(NAME)) } ?: HomeWidgets.style(this, id, view)
        val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val dark = if (night) view.darkWhenDark else view.darkWhenLight
        show(widget, if (dark) WidgetCore.design.dark else WidgetCore.design.light, dark)
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putBoolean(BACKDROP, style.backdrop)
        state.putBoolean(NAME, style.name)
    }

    private fun result() = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)

    private fun save() {
        HomeWidgets.setStyle(this, id, view, style)
        HomeWidgets.redraw(this)
        setResult(RESULT_OK, result())
        finish()
    }

    private fun show(widget: HomeWidget, colors: Palette, dark: Boolean) {
        val title = getString(if (widget is DayStatsWidget) R.string.stats_widget else R.string.starter_widget)
        setTitle(title)
        val size = previewSize(widget)
        val preview = Preview(this)
        fun paint() = preview.show(HomeWidgets.preview(this, widget, id, size, style), size)
        paint()
        fun option(name: Int, hint: Int, on: Boolean, change: (Boolean) -> Unit) = LinearLayout(this).apply {
            val toggle = Toggle(context, colors, on)
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(60)
            setPadding(dp(4), dp(14), dp(4), dp(14))
            background = press(colors, 12)
            addView(LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                addView(text(getString(name), Type.STRONG, 16f, colors.text))
                addView(text(getString(hint), Type.SMALL, 13f, colors.muted))
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(12) })
            addView(toggle, LinearLayout.LayoutParams(dp(48), dp(28)))
            setOnClickListener {
                toggle.on = !toggle.on
                change(toggle.on)
                paint()
            }
            accessibilityDelegate = object : View.AccessibilityDelegate() {
                override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
                    super.onInitializeAccessibilityNodeInfo(host, info)
                    info.className = Switch::class.java.name
                    info.isCheckable = true
                    @Suppress("DEPRECATION")
                    info.isChecked = toggle.on
                }
            }
        }
        val blobs = widget is DayStatsWidget
        val options = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(option(R.string.settings_backdrop, if (blobs) R.string.settings_blobs else R.string.settings_buttons, style.backdrop) {
                style = style.copy(backdrop = it)
            })
            addView(option(R.string.settings_name, if (blobs) R.string.settings_name_blobs else R.string.settings_name_buttons, style.name) {
                style = style.copy(name = it)
            })
        }
        val save = Button(this).apply {
            text = getString(R.string.settings_save)
            typeface = WidgetPainter.typeface(context, Type.STRONG)
            textSize = 16f
            isAllCaps = false
            stateListAnimator = null
            setTextColor(colors.onPrimary)
            background = press(colors, 12, colors.primary)
            setOnClickListener { save() }
        }
        val heading = text(title, Type.VALUE, 26f, colors.text).apply { setPadding(dp(4), 0, dp(4), dp(14)) }
        val wide = LinearLayout.LayoutParams.MATCH_PARENT
        val tall = LinearLayout.LayoutParams.WRAP_CONTENT
        save.minimumHeight = dp(52)
        preview.minimumHeight = dp(size.height.roundToInt() + 40)
        val content = Opening(this, colors.surface, preview).apply {
            setPadding(dp(16), dp(20), dp(16), dp(16))
            if (resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE) {
                addView(preview, LinearLayout.LayoutParams(0, wide, 1f).apply { marginEnd = dp(16) })
                addView(LinearLayout(context).apply {
                    orientation = LinearLayout.VERTICAL
                    addView(heading)
                    addView(View(context), LinearLayout.LayoutParams(wide, 0, 1f))
                    addView(options)
                    addView(save, LinearLayout.LayoutParams(wide, tall))
                }, LinearLayout.LayoutParams(dp(300), wide))
            } else {
                orientation = LinearLayout.VERTICAL
                addView(heading)
                addView(preview, LinearLayout.LayoutParams(wide, tall, 1f))
                addView(options, LinearLayout.LayoutParams(wide, tall).apply { topMargin = dp(8) })
                addView(save, LinearLayout.LayoutParams(wide, tall))
            }
        }
        setContentView(ScrollView(this).apply {
            isFillViewport = true
            addView(content)
            setOnApplyWindowInsetsListener { _, insets ->
                val bars = bars(insets)
                content.setPadding(dp(16) + bars[0], dp(20) + bars[1], dp(16) + bars[2], dp(16) + bars[3])
                insets
            }
        })
        if (Build.VERSION.SDK_INT >= 30) {
            val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (dark) 0 else light, light)
        }
    }

    private fun bars(insets: WindowInsets): IntArray {
        if (Build.VERSION.SDK_INT >= 30) {
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            return intArrayOf(bars.left, bars.top, bars.right, bars.bottom)
        }
        @Suppress("DEPRECATION")
        return intArrayOf(
            insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
            insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
        )
    }

    private fun previewSize(widget: HomeWidget): SizeF {
        val screen = resources.configuration
        val beside = if (screen.orientation == Configuration.ORIENTATION_LANDSCAPE) 380 else 0
        val room = screen.screenWidthDp - 48f - beside
        val tallest = max(widget.usual.height, screen.screenHeightDp - 160f)
        val options = AppWidgetManager.getInstance(this).getAppWidgetOptions(id)
        val width = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH).toFloat()
        val height = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT).toFloat()
        if (width <= 0 || height <= 0) return SizeF(min(widget.usual.width, room), widget.usual.height)
        return HomeWidgets.tight(SizeF(min(width, room), min(height, tallest)))
    }

    private fun text(value: String, type: Type, size: Float, color: Int) = TextView(this).apply {
        text = value
        typeface = WidgetPainter.typeface(context, type)
        textSize = size
        setTextColor(color)
    }

    private fun press(colors: Palette, radius: Int, fill: Int? = null): RippleDrawable {
        fun shape(color: Int) = GradientDrawable().apply {
            cornerRadius = dp(radius).toFloat()
            setColor(color)
        }
        val ripple = ColorStateList.valueOf(colors.text and 0xFFFFFF or (0x1F shl 24))
        return RippleDrawable(ripple, fill?.let(::shape), shape(colors.text))
    }

    private companion object {
        const val BACKDROP = "backdrop"
        const val NAME = "name"
    }
}

private fun Context.dp(value: Int) = (value * resources.displayMetrics.density).roundToInt()

private class Preview(context: Context) : FrameLayout(context) {
    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }

    fun show(views: android.widget.RemoteViews, size: SizeF) {
        removeAllViews()
        val space = LayoutParams(context.dp(size.width.roundToInt()), context.dp(size.height.roundToInt()), Gravity.CENTER)
        addView(views.apply(context.applicationContext, this), space)
    }

    override fun onInterceptTouchEvent(event: MotionEvent) = true

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent) = false
}

@SuppressLint("ViewConstructor")
private class Opening(context: Context, color: Int, private val hole: View) : LinearLayout(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }

    init {
        setWillNotDraw(false)
    }

    override fun onDraw(canvas: Canvas) {
        val radius = context.dp(20).toFloat()
        canvas.drawPath(Path().apply {
            fillType = Path.FillType.EVEN_ODD
            addRect(0f, 0f, width.toFloat(), height.toFloat(), Path.Direction.CW)
            val opening = RectF(hole.left.toFloat(), hole.top.toFloat(), hole.right.toFloat(), hole.bottom.toFloat())
            addRoundRect(opening, radius, radius, Path.Direction.CW)
        }, paint)
    }
}

@SuppressLint("ViewConstructor")
private class Toggle(context: Context, private val colors: Palette, on: Boolean) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    var on = on
        set(value) {
            field = value
            invalidate()
        }

    override fun onDraw(canvas: Canvas) {
        val radius = height / 2f
        paint.color = if (on) colors.primary else colors.border
        canvas.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), radius, radius, paint)
        paint.color = colors.onPrimary
        canvas.drawCircle(if (on) width - radius else radius, radius, context.dp(11).toFloat(), paint)
    }
}
