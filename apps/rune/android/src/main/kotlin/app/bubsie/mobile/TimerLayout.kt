package app.bubsie.mobile

import kotlin.math.max
import kotlin.math.min

internal class Box(val left: Float, val top: Float, val width: Float, val height: Float) {
    val right get() = left + width
    val bottom get() = top + height
}

internal object TimerLayout {
    const val GAP = 8f
    const val TOUCH = 44f
    const val SHORTEST = 64f
    private const val SMALLEST_CLOCK = 8f
    private const val HOURS_PER_SIZE = 3.35f

    /** Three cards in a row that can each show a time like 1:24:05. */
    fun narrowest(fontScale: Float) = (SMALLEST_CLOCK * fontScale * HOURS_PER_SIZE + 10) * 3 + GAP * 2

    class Plan(val row: Boolean, val width: Float, val height: Float, val buttons: List<Box>) {
        val flat = height < 84 && width >= 120
        val tiny = !flat && height < 84
        val named = width >= 84
        val slim = width < 56
        val icons = slim || flat && width < 180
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

        val stateRoom get() = if (flat) width - if (wide) 124 else 66 else width - 10
        val clockPadding get() = if (flat || slim) 0f else 6f
        val doneInLayoutFile get() = if (tiny) 30f else 42f
        val done get() = if (tiny) max(doneInLayoutFile, (height - 10) * .46f) else min(doneInLayoutFile, height - 52)
        fun clockRoom(done: Float) = max(10f, height - if (flat) 10f else done + if (tiny) 10 else 28)
        fun twoLineSize(done: Float) = min(12f, clockRoom(done) / 2.5f).takeIf { !tiny && it >= 9.6f }
        fun loggedSize(length: Int, done: Float): Float {
            val wide = (if (flat) stateRoom else width - 22) / (length * .62f)
            return min(min(largestDigits.toFloat(), 17f), min(wide, clockRoom(done) / 1.25f))
        }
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
