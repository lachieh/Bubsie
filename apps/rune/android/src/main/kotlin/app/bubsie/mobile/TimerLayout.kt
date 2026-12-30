package app.bubsie.mobile

import android.os.Build
import kotlin.math.max
import kotlin.math.min

internal class Box(val left: Float, val top: Float, val width: Float, val height: Float) {
    val right get() = left + width
    val bottom get() = top + height
}

internal object TimerLayout {
    const val GAP = 8f
    const val TOUCH = 44f
    const val SMALLEST_CLOCK = 8f
    private const val STACKED_FROM = 84f
    private const val FLAT_FROM = 120f
    private const val ROUNDING = 1f

    class Plan(
        val row: Boolean, val width: Float, val height: Float, val buttons: List<Box>,
        private val unpadded: Box, private val resizesDone: Boolean,
    ) {
        val flat = unpadded.height < STACKED_FROM && unpadded.width >= FLAT_FROM
        val tiny = !flat && unpadded.height < STACKED_FROM
        val compact = !flat && height < STACKED_FROM
        val named = unpadded.width >= 84
        val slim = width < 56
        val icons = slim || flat && width < 180
        val full = !flat && unpadded.width >= 100 && unpadded.height >= 96
        val wide = flat && width >= 180
        val iconSize = when {
            flat -> 24f
            tiny -> 22f
            !named -> 26f
            full && height < 112 -> 28f
            else -> 32f
        }
        val nameSize = if (!named || tiny) 13f else 16f
        val largestDigits = when {
            compact -> 20
            flat -> 24
            height < 112 -> 22
            else -> 30
        }

        val stateRoom get() = if (flat) width - if (wide) 124 else 66 else width - 10
        val clockPadding get() = if (flat || slim) 0f else 6f
        private val clockWidth get() = if (flat) stateRoom else width - 10 - 2 * clockPadding
        val done get() = when {
            compact -> if (tiny && resizesDone) max(30f, (height - 10) * .46f) else 30f
            else -> if (resizesDone) min(42f, height - 52) else 42f
        }
        private val besideClock get() = when {
            flat -> 12f + 15
            tiny -> 10 + done
            compact -> 10 + 16 + done
            else -> 12 + 16 + done
        }
        private val aboveDone get() = height - besideClock - ROUNDING
        val clockRoom get() = max(10f, aboveDone)
        fun twoLineSize(ems: Float) = min(min(12f, clockRoom / 2.5f), (width - 24) / ems).takeIf { !tiny && it >= 9 }
        fun loggedSize(length: Int): Float {
            val wide = (if (flat) stateRoom else width - 22) / (length * .62f)
            return min(min(largestDigits.toFloat(), 17f), min(wide, clockRoom / 1.25f))
        }

        fun fitsWhatFits(roomier: Plan, clocks: List<Float>) =
            aboveDone >= min(roomier.aboveDone, if (flat) 28f else 15f) &&
                (!flat || width >= min(roomier.width, FLAT_FROM)) &&
                clocks.none { it <= roomier.clockWidth && it > clockWidth }
    }

    fun plan(
        width: Float, height: Float, total: Int, top: Float = 0f, padding: Float = 0f, resizesDone: Boolean = Build.VERSION.SDK_INT >= 31,
    ): Plan {
        val gaps = GAP * (total - 1)
        val (wholeWidth, wholeHeight) = width + 2 * padding to height + 2 * padding
        val rowScore = min(min((wholeWidth - gaps) / total / 100, wholeHeight / 90), 1f)
        val columnHeight = (wholeHeight - gaps) / total
        val columnScore = if (columnHeight < 50) 0f else min(min(wholeWidth / 100, columnHeight / 90), 1f)
        val row = rowScore >= columnScore
        fun card(width: Float, height: Float) =
            if (row) Box(0f, 0f, (width - gaps) / total, min(132f, height))
            else Box(0f, 0f, min(width, 220f), min(132f, (height - gaps) / total))
        val card = card(width, height)
        val usedWidth = if (row) card.width * total + gaps else card.width
        val usedHeight = if (row) card.height else card.height * total + gaps
        val left = (width - usedWidth) / 2
        val first = top + (height - usedHeight) / 2
        return Plan(row, card.width, card.height, List(total) { i ->
            Box(
                left + if (row) i * (card.width + GAP) else 0f,
                first + if (row) 0f else i * (card.height + GAP),
                card.width, card.height,
            )
        }, card(wholeWidth, wholeHeight), resizesDone)
    }
}
