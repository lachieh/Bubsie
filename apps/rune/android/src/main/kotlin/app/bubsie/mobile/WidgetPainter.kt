package app.bubsie.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.text.TextPaint
import android.text.TextUtils
import androidx.core.graphics.PathParser
import androidx.core.graphics.createBitmap
import androidx.core.graphics.withTranslation
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** A drawing and where it sits in the widget, in dp. */
internal class Drawing(val bitmap: Bitmap, val box: Box)

/**
 * RemoteViews cannot use the app's fonts or its blobs, so both are drawn here.
 * All coordinates are dp. [scale] is pixels per dp, less than the screen's when a
 * large widget would exceed the system's limit for one update.
 */
internal class WidgetPainter(context: Context, private val design: Design, private val scale: Float) : Measure {
    private val density = context.resources.displayMetrics.densityDpi
    private val screen = context.resources.displayMetrics.density
    private val paint = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply { isLinearText = true }
    private val fonts = Type.entries.associateWith { typeface(context, it) }

    private fun text(type: Type, size: Float) = paint.apply {
        typeface = fonts[type]
        letterSpacing = type.tracking
        textSize = size
        style = Paint.Style.FILL
    }

    override fun width(text: String, type: Type, size: Float): Float {
        // Measure large, because Android rounds advances at small sizes.
        return text(type, 100f).measureText(text) * size / 100
    }

    private fun draw(left: Float, top: Float, width: Float, height: Float, paint: Canvas.() -> Unit): Drawing {
        val bitmap = createBitmap(max(1, ceil(width * scale).toInt()), max(1, ceil(height * scale).toInt()))
        bitmap.density = (density * scale / screen).roundToInt()
        Canvas(bitmap).apply { scale(scale, scale); translate(-left, -top); paint() }
        return Drawing(bitmap, Box(left, top, width, height))
    }

    private fun Canvas.line(text: String, type: Type, size: Float, height: Float, left: Float, top: Float, color: Int) {
        val brush = text(type, size)
        brush.color = color
        val metrics = brush.fontMetrics
        drawText(text, left, top + (height - metrics.descent - metrics.ascent) / 2, brush)
    }

    private fun ellipsize(text: String, type: Type, size: Float, width: Float) =
        TextUtils.ellipsize(text, text(type, size), width, TextUtils.TruncateAt.END).toString()

    private fun Canvas.icon(name: String, size: Float, left: Float, top: Float, color: Int, weight: Float = 1.75f) =
        withTranslation(left, top) {
            scale(size / 24, size / 24)
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = weight
            paint.strokeCap = Paint.Cap.ROUND
            paint.strokeJoin = Paint.Join.ROUND
            paint.color = color
            drawPath(PathParser.createPathFromPathData(design.icon(name)), paint)
        }

    private fun Canvas.round(box: Box, radius: Float, color: Int, border: Float = 0f) {
        paint.color = color
        paint.style = if (border > 0) Paint.Style.STROKE else Paint.Style.FILL
        paint.strokeWidth = border
        val inset = border / 2
        val edge = RectF(box.left + inset, box.top + inset, box.right - inset, box.bottom - inset)
        drawRoundRect(edge, radius - inset, radius - inset, paint)
    }

    fun name(baby: String, width: Float, colors: Palette): Drawing {
        val text = ellipsize(baby, Type.STRONG, 12f, width - 18)
        val pill = width(text, Type.STRONG, 12f) + 18
        val left = (width - pill) / 2
        return draw(left, 0f, pill, 18f) {
            round(Box(left, 0f, pill, 18f), 9f, colors.raised)
            line(text, Type.STRONG, 12f, 18f, left + 9, 0f, colors.ink)
        }
    }

    /** One page of blobs. [hidden] shows only which stats the widget holds. */
    fun stats(
        stats: List<Stat>, lines: List<List<StatsLayout.Line>>, plan: StatsLayout.Plan,
        top: Float, height: Float, colors: Palette, hidden: Boolean,
    ): Drawing {
        val left = (plan.span - plan.usedWidth) / 2
        val first = top + (height - plan.usedHeight) / 2
        return draw(left, first, plan.usedWidth, plan.usedHeight) {
            stats.forEachIndexed { i, stat ->
                val x = left + if (plan.row) i * (plan.width + StatsLayout.GAP) else 0f
                val y = first + if (plan.row) 0f else i * (plan.height + StatsLayout.GAP)
                withTranslation(x, y) {
                    blob(design.shapes[stat.shape], plan.width, plan.height, colors.fill(stat.kind))
                    if (hidden) locked(stat.text.title, plan.width, plan.height, colors)
                    else lines(lines[i], plan.width, plan.height, colors, colors.ink(stat.kind))
                }
            }
        }
    }

    private fun Canvas.blob(shape: FloatArray, width: Float, height: Float, color: Int) {
        // Path takes x and y for each corner. CSS lists every x, then every y.
        val radii = FloatArray(8) { if (it % 2 == 0) shape[it / 2] * width else shape[4 + it / 2] * height }
        paint.style = Paint.Style.FILL
        paint.color = color
        drawPath(Path().apply { addRoundRect(0f, 0f, width, height, radii, Path.Direction.CW) }, paint)
    }

    private fun Canvas.lines(lines: List<StatsLayout.Line>, width: Float, height: Float, colors: Palette, ink: Int) {
        var y = (height - lines.sumOf { (it.height + it.margin).toDouble() }.toFloat()) / 2
        for (line in lines) {
            y += line.margin
            var x = (width - line.width) / 2
            if (line.dot) {
                paint.style = Paint.Style.FILL
                paint.color = ink
                drawCircle(x + StatsLayout.DOT / 2, y + line.height / 2, StatsLayout.DOT / 2, paint)
                x += StatsLayout.DOT + 4
            }
            val color = when (line.role) {
                StatsLayout.Role.VALUE -> colors.text
                StatsLayout.Role.SINCE -> colors.ink
                else -> colors.muted
            }
            line(line.text, line.type, line.size, line.height, x, y, color)
            y += line.height
        }
    }

    private fun Canvas.locked(title: String, width: Float, height: Float, colors: Palette) {
        val top = (height - 18 - 5 - 16) / 2
        icon("lock", 18f, (width - 18) / 2, top, colors.muted, 2f)
        val label = title.uppercase()
        line(label, Type.LABEL, 12f, 16f, (width - width(label, Type.LABEL, 12f)) / 2, top + 23, colors.muted)
    }

    /** Which stats are on screen. Tapping it moves to the next page. */
    fun dots(stats: List<Stat>, page: Int, plan: StatsLayout.Plan, top: Float, height: Float, colors: Palette): Drawing {
        val shown = page until page + plan.count
        val sizes = stats.indices.map { if (it in shown) 12f else 5f }
        val tall = 10 + sizes.sum() + 4 * (sizes.size - 1)
        val left = dotsLeft(plan)
        val first = top + (height - tall) / 2
        return draw(left, first, StatsLayout.PILL, tall) {
            round(Box(left, first, StatsLayout.PILL, tall), 6f, colors.raised)
            var y = first + 5
            sizes.forEachIndexed { i, size ->
                val color = if (i in shown) colors.ink(stats[i].kind) else colors.border
                round(Box(left + 3.5f, y, 5f, size), 2.5f, color)
                y += size + 4
            }
        }
    }

    fun buttons(actions: List<Pair<Action, Face>>, plan: TimerLayout.Plan, colors: Palette, hidden: Boolean): Drawing {
        val first = plan.buttons.first()
        val last = plan.buttons.last()
        return draw(first.left, first.top, last.right - first.left, last.bottom - first.top) {
            actions.forEachIndexed { i, (action, face) ->
                val box = plan.buttons[i]
                if (hidden || face == Face.Ready) button(action, box, plan, colors, hidden)
                else card(action, face, box, plan, colors)
            }
        }
    }

    private fun Canvas.button(action: Action, box: Box, plan: TimerLayout.Plan, colors: Palette, hidden: Boolean) {
        val ink = colors.ink(action.kind)
        round(box, 16f, colors.fill(action.kind))
        round(box, 16f, ink and 0xFFFFFF or (0x99 shl 24), 2f)
        val iconSize = if (hidden) 18f else plan.iconSize
        val size = if (hidden) 13f else plan.nameSize
        val name = width(action.name, Type.STRONG, size)
        val nameHeight = size * 1.25f
        if (plan.flat) {
            val left = box.left + (box.width - iconSize - 9 - name) / 2
            icon(if (hidden) "lock" else action.kind, iconSize, left, box.top + (box.height - iconSize) / 2, if (hidden) colors.muted else ink)
            line(action.name, Type.STRONG, size, box.height, left + iconSize + 9, box.top, colors.text)
            return
        }
        val gap = if (plan.tiny) 3f else 6f
        val full = plan.full && !hidden
        val tall = iconSize + gap + nameHeight + if (full) 3 + 15 else 0
        var y = box.top + (box.height - tall) / 2
        val middle = box.left + box.width / 2
        icon(if (hidden) "lock" else action.kind, iconSize, middle - iconSize / 2, y, if (hidden) colors.muted else ink)
        y += iconSize + gap
        line(action.name, Type.STRONG, size, nameHeight, middle - name / 2, y, colors.text)
        if (full) {
            val variant = ellipsize(action.variant, Type.BODY, 12f, box.width - 12)
            line(variant, Type.BODY, 12f, 15f, middle - width(variant, Type.BODY, 12f) / 2, y + nameHeight + 3, colors.ink)
        }
    }

    /** Everything on a running timer except its ticking digits, which only a real Chronometer can draw. */
    private fun Canvas.card(action: Action, face: Face, box: Box, plan: TimerLayout.Plan, colors: Palette) {
        val logged = face is Face.Logged
        val ink = colors.ink(action.kind)
        round(box, 16f, colors.raised)
        round(box, 16f, colors.line, 1f)
        val state = when (face) {
            is Face.Logged -> action.variant
            is Face.Paused -> PAUSED
            else -> action.running
        }
        val digits = plan.digits(box)
        if (plan.flat) {
            if (plan.wide) icon(action.kind, 20f, box.left + 10, box.top + (box.height - 20) / 2, ink)
            val text = ellipsize(state, Type.STRONG, 12f, digits.width)
            line(text, Type.STRONG, 12f, 15f, digits.left, digits.bottom + 2, colors.ink)
        } else if (!plan.tiny) {
            val size = if (plan.named) 15f else 16f
            val text = if (plan.named) ellipsize(state, Type.STRONG, 12f, box.width - 10 - size - 4) else ""
            val wide = size + if (plan.named) 4 + width(text, Type.STRONG, 12f) else 0f
            val left = box.left + (box.width - wide) / 2
            icon(action.kind, size, left, box.top + 7, ink)
            line(text, Type.STRONG, 12f, size, left + size + 4, box.top + 7, colors.ink)
        }
        if (logged) {
            val room = if (plan.flat) digits.width else plan.width - 22
            val size = min(min(plan.largestDigits.toFloat(), 17f), room / (LOGGED.length * .62f))
            val left = if (plan.flat) digits.left else box.left + (box.width - width(LOGGED, Type.STRONG, size)) / 2
            line(LOGGED, Type.STRONG, size, digits.height, left, digits.top, colors.text)
        }
        val done = plan.done(box)
        if (logged) round(done, 12f, colors.border, 1f) else round(done, 12f, colors.primary)
        val color = if (logged) colors.ink else colors.onPrimary
        if (plan.flat && !plan.wide) {
            val middle = done.top + done.height / 2 - 10
            icon(if (logged) "undo" else "check", 20f, done.left + done.width / 2 - 10, middle, color, 2.3f)
        } else {
            val text = if (logged) "Undo" else "Done"
            line(text, Type.STRONG, 14f, done.height, done.left + (done.width - width(text, Type.STRONG, 14f)) / 2, done.top, color)
        }
    }

    companion object {
        private const val PAUSED = "Paused"
        private const val LOGGED = "Logged"
        private val typefaces = mutableMapOf<Type, Typeface>()

        fun dotsLeft(plan: StatsLayout.Plan) =
            (plan.span + plan.usedWidth) / 2 + StatsLayout.GAP - 2

        @Synchronized
        fun typeface(context: Context, type: Type) = typefaces.getOrPut(type) {
            if (type.serif) Typeface.createFromAsset(context.assets, "fonts/InstrumentSerif-Regular.ttf")
            else Typeface.Builder(context.assets, "fonts/PlusJakartaSans.ttf")
                .setFontVariationSettings("'wght' ${type.weight}").build()!!
        }
    }
}
