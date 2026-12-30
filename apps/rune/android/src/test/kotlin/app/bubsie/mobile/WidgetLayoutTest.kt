package app.bubsie.mobile

import org.junit.Assert.*
import org.junit.Test
import kotlin.math.min

class WidgetLayoutTest {
    private val mockup = javaClass.getResource("/widget-mockup.txt")!!.readText().trim().lines().map { it.split('|') }

    private val measure = Measure { text, type, size ->
        val letter = if (type.serif) .42f else .5f + (type.weight - 400) / 5000f
        text.length * size * (letter + type.tracking)
    }

    private val shapes = listOf(
        "60 40 45 55 55 60 40 45", "50 50 45 55 45 55 50 50", "45 55 60 40 50 45 55 50", "55 45 40 60 48 52 58 42",
        "42 58 52 48 58 44 56 42", "52 48 58 42 42 56 44 58", "48 52 44 56 60 46 54 40",
    ).map { shape ->
        val radii = shape.split(' ').map { it.toFloat() }
        val (a, b, c, d, e) = radii
        val (f, g, h) = radii.drop(5)
        val extent = maxOf(100f, maxOf(a + b, c + d, maxOf(e + h, f + g)))
        radii.map { it / extent }.toFloatArray()
    }

    private val usual = listOf(
        StatText("18 oz", "Fed", "1h 20m ago", "4 oz · Bottle", false),
        StatText("5h 40m", "Sleep", "awake 1h 25m", "slept 50m", false),
        StatText("6", "Diapers", "2h ago", "Wet + Soiled", false),
    )
    private val asleep = usual.toMutableList().apply { set(1, StatText("6h 5m", "Sleep", "asleep now", "slept 50m", true)) }

    @Test fun statsMatchTheMockupAtEverySize() {
        val rows = mockup.filter { it[0] == "stats" }
        assertTrue(rows.size > 400)
        for ((_, name, width, height, count) in rows) {
            val row = rows.first { it[1] == name && it[2] == width && it[3] == height }
            val plan = StatsLayout.plan(width.toFloat(), height.toFloat(), 3)
            val at = "$name $width x $height"
            assertEquals(at, count.toInt(), plan.count)
            if (plan.count > 1) assertEquals(at, row[5] == "row", plan.row)
            assertEquals(at, row[6].toFloat(), plan.width, .02f)
            assertEquals(at, row[7].toFloat(), plan.height, .02f)
            val stats = if (name == "asleep") asleep else usual
            val fit = StatsLayout.fit(stats, plan.width, plan.height, shapes, measure)
            assertEquals(at, row[8].toInt(), fit.lines)
            assertEquals(at, row[9].toFloat(), fit.scale, .011f)
            val shown = fit.stats.joinToString(";") { lines ->
                lines.joinToString("/") { line ->
                    if (line.role == StatsLayout.Role.TITLE) stats.first { it.title.uppercase() == line.text }.title else line.text
                }
            }
            assertEquals(at, row[10], shown)
        }
    }

    @Test fun theTotalAndItsNameAreNeverDropped() {
        for (width in 40..420 step 20) for (height in 40..400 step 20) {
            val plan = StatsLayout.plan(width.toFloat(), height.toFloat(), 3)
            assertTrue(plan.count in 1..3)
            for (lines in StatsLayout.fit(usual, plan.width, plan.height, shapes, measure).stats) {
                assertEquals(listOf(StatsLayout.Role.VALUE, StatsLayout.Role.TITLE), lines.take(2).map { it.role })
            }
        }
    }

    @Test fun statsStayInsideTheWidgetBesideTheDots() {
        for (width in 90..420 step 10) for (height in 50..400 step 10) {
            val plan = StatsLayout.plan(width.toFloat(), height.toFloat(), 3)
            assertTrue(plan.usedWidth <= plan.span + .01f)
            assertTrue(plan.usedHeight <= height + .01f)
            if (plan.count < 3) {
                assertTrue(plan.dots + StatsLayout.PILL <= width + .01f)
            }
        }
    }

    @Test fun timerButtonsMatchTheMockupAtEverySize() {
        val rows = mockup.filter { it[0] == "starter" }
        assertTrue(rows.size > 150)
        for (row in rows) {
            val at = "${row[2]} x ${row[3]}"
            val plan = TimerLayout.plan(row[2].toFloat(), row[3].toFloat(), 3)
            assertEquals(at, row[4] == "row", plan.row)
            assertEquals(at, row[5].toFloat(), plan.width, .02f)
            assertEquals(at, row[6].toFloat(), plan.height, .02f)
            assertEquals(at, row[7].toBoolean(), plan.flat)
            assertEquals(at, row[8].toBoolean(), plan.tiny)
        }
    }

    @Test fun everyButtonIsVisibleAtEverySize() {
        for (count in 1..5) for (width in 130..420 step 10) for (height in 50..400 step 10) {
            val plan = TimerLayout.plan(width.toFloat(), height.toFloat(), count)
            val at = "$count at $width x $height"
            assertEquals(count, plan.buttons.size)
            for ((i, box) in plan.buttons.withIndex()) {
                assertTrue(at, box.left >= -.01f && box.right <= width + .01f)
                assertTrue(at, box.top >= -.01f && box.bottom <= height + .01f)
                plan.buttons.getOrNull(i + 1)?.let { assertTrue(at, it.left >= box.right || it.top >= box.bottom) }
            }
        }
    }

    @Test fun aLoggedCardHasRoomForItsWordAboveUndo() {
        for (width in 114..420 step 10) for (height in 56..400) {
            val plan = TimerLayout.plan(width.toFloat(), height.toFloat(), 3)
            for (done in listOf(plan.done, plan.doneInLayoutFile)) {
                val word = plan.loggedSize(6, done)
                val icon = min(20f, plan.clockRoom(done))
                val shown = if (plan.slim) icon else word * 1.25f
                val at = "$shown in ${plan.width} x ${plan.height} with $done"
                if (!plan.slim) assertTrue(at, word in 6f..17f)
                plan.twoLineSize(done)?.let { assertTrue(at, it >= 9.6f && it * 2.5f <= plan.clockRoom(done) + .01f) }
                if (!plan.flat) assertTrue(at, shown + done + (if (plan.tiny) 10 else 28) <= plan.height + .01f)
            }
            if (!plan.flat && !plan.tiny) assertTrue("$width x $height", plan.clockRoom(plan.done) >= 23.9f)
        }
    }
}
