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

        /** The Done or Undo button inside a running card. */
        fun done(card: Box) = if (flat) {
            val width = if (wide) 76f else TOUCH
            Box(card.right - 6 - width, card.top + 6, width, card.height - 12)
        } else {
            val height = if (tiny) max(30f, (card.height - 10) * .46f) else 42f
            Box(card.left + 5, card.bottom - 5 - height, card.width - 10, height)
        }

        /** Reaches the card's edge, and 44dp where the card has it. */
        fun doneTouch(card: Box): Box {
            val done = done(card)
            if (flat) return Box(done.left, card.top, card.right - done.left, card.height)
            val height = min(card.height, max(TOUCH, card.bottom - done.top))
            return Box(card.left, card.bottom - height, card.width, height)
        }

        fun digits(card: Box): Box {
            if (flat) {
                val room = width - if (wide) 124 else 70
                val left = card.left + if (wide) 10 + 20 + 6 else 10
                return Box(left, card.top + (card.height - 43.4f) / 2, room, 26.4f)
            }
            val top = if (tiny) card.top + 5 else card.top + 7 + if (named) 15 else 16
            // Narrower than the card so ticking digits stop where the drawing would.
            val room = max(8f, (width - 22) * .94f)
            return Box(card.left + (width - room) / 2, top, room, done(card).top - top)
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
