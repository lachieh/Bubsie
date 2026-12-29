package app.bubsie.mobile

import kotlin.math.max
import kotlin.math.min

internal class Box(val left: Float, val top: Float, val width: Float, val height: Float) {
    val right get() = left + width
    val bottom get() = top + height
}

/** Timer starter in dp. Every button is always visible, side by side or stacked. */
internal object TimerLayout {
    const val GAP = 8f
    const val TOUCH = 44f

    class Plan(val row: Boolean, val width: Float, val height: Float, val buttons: List<Box>) {
        val flat = height < 84 && width >= 120
        val tiny = !flat && height < 84
        val named = width >= 84
        /** Too narrow for the words on its buttons, which become icons. */
        val slim = width < 56
        val icons = slim || flat && width < 180
        /** Room for what the button will log. */
        val full = !flat && width >= 100 && height >= 96
        val wide = flat && width >= 180
        val iconSize = when {
            flat -> 24f
            tiny -> 22f
            width < 84 -> 26f
            full && height < 112 -> 28f
            else -> 32f
        }
        val nameSize = if (width < 84 || tiny) 13f else 16f
        val largestDigits = when {
            tiny -> 20
            flat -> 24
            height < 112 -> 22
            else -> 30
        }

        /** Space for a running card's name beside or above its clock. */
        val stateRoom get() = if (flat) width - if (wide) 124 else 66 else width - 10
        val clockPadding get() = if (flat || slim) 0f else 6f
        /** "Logged" stands where the clock would. */
        fun loggedSize(length: Int) = min(min(largestDigits.toFloat(), 17f), (if (flat) stateRoom else width - 22) / (length * .62f))
        /** The design's share of a short card. The layout file's 30dp is its least. */
        val tinyDone get() = max(30f, (height - 10) * .46f)
    }

    fun plan(width: Float, height: Float, total: Int, top: Float = 0f): Plan {
        val gaps = GAP * (total - 1)
        val rowWidth = (width - gaps) / total
        val columnHeight = (height - gaps) / total
        val rowScore = min(min(rowWidth / 100, height / 90), 1f)
        val columnScore = if (columnHeight < 50) 0f else min(min(width / 100, columnHeight / 90), 1f)
        val row = rowScore >= columnScore
        val buttonWidth = if (row) rowWidth else min(width, 220f)
        val buttonHeight = min(132f, if (row) height else columnHeight)
        val usedWidth = if (row) buttonWidth * total + gaps else buttonWidth
        val usedHeight = if (row) buttonHeight else buttonHeight * total + gaps
        val left = (width - usedWidth) / 2
        val first = top + (height - usedHeight) / 2
        return Plan(row, buttonWidth, buttonHeight, List(total) { i ->
            Box(
                left + if (row) i * (buttonWidth + GAP) else 0f,
                first + if (row) 0f else i * (buttonHeight + GAP),
                buttonWidth, buttonHeight,
            )
        })
    }
}
