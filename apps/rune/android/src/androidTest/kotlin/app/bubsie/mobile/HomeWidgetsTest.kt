package app.bubsie.mobile

import android.app.PendingIntent
import android.appwidget.AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN
import android.appwidget.AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD
import android.content.Context
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import android.graphics.drawable.BitmapDrawable
import android.util.SizeF
import android.view.View
import android.view.View.MeasureSpec
import android.view.ViewGroup
import android.widget.Chronometer
import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.TextView
import androidx.core.graphics.createBitmap
import androidx.core.view.children
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import kotlin.math.abs
import kotlin.math.roundToInt

/** Applies the same RemoteViews a launcher gets, at the approved mockup's sizes. */
@RunWith(AndroidJUnit4::class)
class HomeWidgetsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val density = context.resources.displayMetrics.density
    private val now = System.currentTimeMillis()
    private val stats = DayStatsWidget()
    private val starter = TimerStarterWidget()
    private val statSizes = listOf(349 to 140, 349 to 102, 276 to 102, 203 to 102, 130 to 102, 130 to 338, 130 to 220, 130 to 160, 90 to 64)
    private val starterSizes = listOf(349 to 102, 276 to 102, 203 to 102, 130 to 102, 130 to 338, 130 to 220, 203 to 220, 203 to 64, 130 to 64)

    private fun facts(
        baby: String? = null, asleep: Boolean = false, pausedFeed: Boolean = false, dark: Boolean = false, now: Long = this.now,
    ): String {
        fun minutesAgo(minutes: Int) = now - minutes * 60_000L
        fun time(minutes: Int) = Instant.ofEpochMilli(minutesAgo(minutes)).toString()
        fun stat(kind: String, title: String, value: String, started: Int, ended: Int?, detail: String) = JSONObject()
            .put("kind", kind).put("title", title).put("value", value).put("finished_sleep_ms", 20_400_000L)
            .put("last", JSONObject().put("started", time(started)).put("ended", ended?.let(::time) ?: JSONObject.NULL).put("detail", detail))
        fun action(kind: String, name: String, variant: String, running: String, timer: JSONObject? = null) = JSONObject()
            .put("kind", kind).put("name", name).put("variant", variant).put("running", running)
            .put("instant", kind == "diaper").put("last", ID)
            .put("start", if (timer == null) "secret-scope/$kind/start" else JSONObject.NULL)
            .put("finish", "secret-scope/$kind/{id}/live/finish").put("undo", "secret-scope/$kind/{id}/undo")
            .put("timer", timer ?: JSONObject.NULL)
        fun timer(minutes: Int, seconds: Long?) = JSONObject().put("id", ID).put("started", minutesAgo(minutes))
            .put("elapsed_seconds", seconds ?: JSONObject.NULL).put("finish", "secret-scope/finish")
        return JSONObject().put("scope", "secret-scope").put("clock_offset_ms", 0).put("day", Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).toLocalDate().toString())
            .put("theme", if (dark) "Dark" else "Light").put("baby", baby ?: JSONObject.NULL)
            .put("stats", JSONArray(listOf(
                stat("feed", "Fed", "18 oz", 80, 62, "4 oz · Bottle"),
                stat("sleep", "Sleep", "5h 40m", 135, if (asleep) null else 85, if (asleep) "" else "slept 50m"),
                stat("diaper", "Diapers", "6", 120, 120, "Wet + Soiled"),
            )))
            .put("actions", JSONArray(listOf(
                action("feed", "Feed", "Breast · Right", "Feeding", if (pausedFeed) timer(20, 491) else null),
                action("sleep", "Sleep", "Crib", "Asleep", if (asleep) timer(84, null) else null),
                action("diaper", "Diaper", "Wet", "Feeding"),
            ))).toString()
    }

    /** A diaper this widget logged. Bubsie saved it, or could not. */
    private fun logged(saved: Boolean) = Tap("diaper", "secret-scope", Op.START, now, "tapped", "x", lasting = true, answer = saved)

    private fun themed(dark: Boolean, dpi: Int = context.resources.configuration.densityDpi): Context = context.createConfigurationContext(
        Configuration(context.resources.configuration).apply {
            densityDpi = dpi
            uiMode = uiMode and Configuration.UI_MODE_NIGHT_MASK.inv() or
                if (dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        }
    )

    private fun build(
        widget: HomeWidget, facts: String?, size: Pair<Int, Int>, category: Int = WIDGET_CATEGORY_HOME_SCREEN,
        locked: Boolean = false, backdrop: Boolean = false, taps: List<Tap> = emptyList(), on: Context = context, now: Long = this.now,
    ): RemoteViews {
        val hidden = !WidgetPolicy.showDetails(category, locked)
        val view = WidgetCore.view(facts, now, now, hidden)
        val frame = HomeWidgets.frame(on, view, SizeF(size.first.toFloat(), size.second.toFloat()), locked, category, 1)
        return if (widget is DayStatsWidget) widget.build(frame, 1, backdrop, 0, 0) else starter.build(frame, backdrop, taps)
    }

    private fun lay(views: RemoteViews, size: Pair<Int, Int>, on: Context = context): View {
        val panel = views.apply(on, FrameLayout(on))
        lay(panel, size, on.resources.displayMetrics.density)
        return panel
    }

    private fun lay(panel: View, size: Pair<Int, Int>, density: Float = this.density) {
        val width = (size.first * density).roundToInt()
        val height = (size.second * density).roundToInt()
        panel.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY))
        panel.layout(0, 0, width, height)
    }

    private fun draw(panel: View): Bitmap =
        createBitmap(panel.width, panel.height).also { panel.draw(Canvas(it)) }

    private fun View.all(): Sequence<View> = sequenceOf(this) +
        ((this as? ViewGroup)?.children?.flatMap { it.all() } ?: emptySequence())

    private fun View.shown() = all().filter { view ->
        generateSequence(view) { it.parent as? View }.takeWhile { it !== this }.all { it.visibility == View.VISIBLE }
    }

    private fun bounds(root: View, view: View) = Rect(0, 0, view.width, view.height)
        .also { (root as ViewGroup).offsetDescendantRectToMyCoords(view, it) }

    private fun onMain(check: () -> Unit) = instrumentation.runOnMainSync(check)

    @Test fun nothingPrivateReachesALockedKeyguardOrUnknownHost() = onMain {
        val saved = facts(baby = "River", asleep = true, pausedFeed = true)
        val taps = listOf(true, false).map { answer -> listOf(logged(answer)) }
        for (widget in listOf(stats, starter)) for (size in listOf(349 to 124, 130 to 102)) for (tap in taps) {
            val home = build(widget, saved, size, taps = tap)
            val panel = lay(home, size)
            val descriptions = panel.all().mapNotNull { it.contentDescription?.toString() }.joinToString()
            assertTrue(descriptions, descriptions.contains("River"))
            for ((category, locked) in listOf(
                WIDGET_CATEGORY_KEYGUARD to false, WIDGET_CATEGORY_KEYGUARD to true,
                WIDGET_CATEGORY_HOME_SCREEN to true, 0 to false, 0 to true,
            )) {
                // A host may reuse the views that were showing details.
                home.reapply(context, panel)
                build(widget, saved, size, category, locked, taps = tap).reapply(context, panel)
                lay(panel, size)
                for (view in panel.all()) {
                    assertFalse(view is Chronometer)
                    val text = "${view.contentDescription} ${(view as? TextView)?.text}"
                    for (secret in listOf("River", "18", "5h", "ago", "asleep", "Wet", "Bottle", "Breast", "Crib", "Logged", "Paused", "Not saved", "Still on")) {
                        assertFalse("$secret in $text", text.contains(secret))
                    }
                }
                // The drawings match those of a phone that has never signed in.
                val stranger = lay(build(widget, null, size, category, locked), size)
                assertTrue(draw(panel).sameAs(draw(stranger)))
            }
        }
    }

    @Test fun aLockedHomeScreenOffersToRefreshAndOtherHostsOpenBubsie() = onMain {
        val store = context.store()
        val before = store.getString("snapshot", null)
        fun tap(category: Int, locked: Boolean): PendingIntent {
            val view = WidgetCore.view(null, now, now, true)
            return HomeWidgets.frame(context, view, SizeF(276f, 102f), locked, category, 1).tap
        }
        try {
            store.edit().putString("snapshot", "{\"scope\":\"x\"}").commit()
            val open = HomeWidgets.open(context)
            assertFalse(tap(WIDGET_CATEGORY_HOME_SCREEN, true) == open)
            assertEquals(open, tap(WIDGET_CATEGORY_HOME_SCREEN, false))
            assertEquals(open, tap(WIDGET_CATEGORY_KEYGUARD, true))
            assertEquals(open, tap(0, true))
            store.edit().putString("snapshot", "{}").commit()
            assertEquals(open, tap(WIDGET_CATEGORY_HOME_SCREEN, true))
        } finally {
            store.edit().putString("snapshot", before).commit()
        }
    }

    @Test fun aBackdropMeetsTheContentAndNeverMovesOrResizesIt() = onMain {
        // The last size of each leaves room above and below, where content stops growing.
        for ((widget, sizes) in listOf(stats to statSizes + (203 to 160), starter to starterSizes + (276 to 220))) {
            for (size in sizes) for (baby in listOf(null, "River")) {
                fun content(backdrop: Boolean): List<Pair<Int, Rect>> {
                    val panel = lay(build(widget, facts(baby, asleep = true), size, backdrop = backdrop), size)
                    val behind = panel.findViewById<View>(R.id.backdrop)
                    assertEquals(if (backdrop) View.VISIBLE else View.GONE, behind.visibility)
                    if (backdrop) {
                        val edges = Rect()
                        panel.shown().filter { it.id in listOf(R.id.blob, R.id.fill, R.id.baby_name) }
                            .forEach { edges.union(bounds(panel, it)) }
                        panel.shown().firstOrNull { it.id == R.id.dots }?.let { edges.union(bounds(panel, it).right, edges.top) }
                        val box = bounds(panel, behind).run {
                            Rect(left + behind.paddingLeft, top + behind.paddingTop, right - behind.paddingRight, bottom - behind.paddingBottom)
                        }
                        for ((edge, expected) in listOf(
                            box.left to edges.left, box.top to edges.top, box.right to edges.right, box.bottom to edges.bottom,
                        )) assertEquals("$size $baby $box $edges", expected.toFloat(), edge.toFloat(), 2f)
                    }
                    return panel.shown().filter { it !== behind }.map { it.id to bounds(panel, it) }.toList()
                }
                assertEquals("$size", content(false), content(true))
            }
        }
    }

    @Test fun cellsShareAViewThatIsSmallerThanReported() = onMain {
        val gap = 8 * density
        for ((widget, sizes, cell) in listOf(
            Triple(stats, listOf(349 to 102, 130 to 338), R.id.blob), Triple(starter, starterSizes, R.id.fill),
        )) for (size in sizes) {
            // The Pixel launcher gives 4.6% less height than it reports.
            val real = size.first to (size.second * .954f).roundToInt()
            val panel = lay(build(widget, facts(asleep = true), size), real)
            val cells = panel.shown().filter { it.id == cell }.map { bounds(panel, it) }.toList()
            assertEquals("$size", 3, cells.size)
            for ((first, second) in cells.zipWithNext()) {
                val between = if (second.left > first.left) second.left - first.right else second.top - first.bottom
                assertEquals("$size", gap, between.toFloat(), 1.5f)
                assertEquals("$size", first.width().toFloat(), second.width().toFloat(), 1.5f)
                assertEquals("$size", first.height().toFloat(), second.height().toFloat(), 1.5f)
            }
            for (box in cells) assertTrue("$size $box", box.left >= 0 && box.top >= 0 && box.right <= panel.width && box.bottom <= panel.height)
        }
    }

    @Test fun everyButtonIsAtLeast44dpWhereItsCardIs() = onMain {
        val touch = (44 * density).toInt()
        for (size in starterSizes) for (taps in listOf(emptyList(), listOf(logged(true)), listOf(logged(false)))) {
            val panel = lay(build(starter, facts(asleep = true, pausedFeed = true), size, taps = taps), size)
            val card = panel.shown().first { it.id == R.id.card }
            val targets = panel.shown().filter { it.hasOnClickListeners() && it.id != android.R.id.background }.toList()
            // Tapping anywhere on a failure clears it, as well as its button.
            assertEquals("$size", if (taps.any { it.answer == false }) 4 else 3, targets.size)
            for (target in targets) {
                assertTrue("$size ${target.width}", target.width >= minOf(touch, card.width) - 1)
                assertTrue("$size ${target.height}", target.height >= minOf(touch, card.height) - 1)
                assertNotNull(target.contentDescription)
            }
        }
        for (size in statSizes.filter { it.first < 276 && it.second < 200 }) {
            val panel = lay(build(stats, facts(), size), size)
            val next = panel.shown().first { it.id == R.id.next }
            assertEquals(44 * density, next.width.toFloat(), 1.5f)
            val dots = bounds(panel, panel.shown().first { it.id == R.id.dots })
            assertTrue("$size", bounds(panel, next).contains(dots))
        }
    }

    @Test fun aTimerFromAnOldCopyShowsNoTime() = onMain {
        val size = 349 to 102
        fun clock(seen: Long): String {
            val view = WidgetCore.view(facts(asleep = true), now, seen, false)
            val frame = HomeWidgets.frame(context, view, SizeF(349f, 102f), false, WIDGET_CATEGORY_HOME_SCREEN, 1)
            return lay(starter.build(frame, false, emptyList()), size).all().filterIsInstance<Chronometer>().single().text.toString()
        }
        assertTrue(clock(now), clock(now).startsWith("1:24:0"))
        assertEquals("—", clock(now - 31 * 60_000L))
    }

    @Test fun aPageChangeMovesOnlyWhenThePageDiffers() = onMain {
        val size = 203 to 102
        val view = WidgetCore.view(facts(), now, now, false)
        val frame = HomeWidgets.frame(context, view, SizeF(203f, 102f), false, WIDGET_CATEGORY_HOME_SCREEN, 1)
        fun pages(page: Int, from: Int): List<List<String>> {
            val panel = lay(stats.build(frame, 1, false, page, from), size)
            return (panel.findViewById<ViewGroup>(R.id.page)).children.map { group ->
                val blobs = group.all().filter { it.id == R.id.words }.toList()
                // A page without a size is drawn blank, which looks like a blink.
                for (blob in blobs) assertTrue(blob.width > 0 && blob.height > 0 && group.visibility == View.VISIBLE)
                blobs.map { it.contentDescription.toString().substringBefore(',') }
            }.toList()
        }
        assertEquals(listOf(listOf("Fed", "Sleep")), pages(0, 0))
        assertEquals(listOf(listOf("Fed", "Sleep"), listOf("Sleep", "Diapers")), pages(1, 0))
        assertEquals(listOf(listOf("Sleep", "Diapers"), listOf("Fed", "Sleep")), pages(2, 1))
        assertEquals(listOf(listOf("Sleep", "Diapers")), pages(1, 1))
    }

    @Test fun settingsFollowAWidgetThroughRestoreAndEndWithIt() {
        HomeWidgets.setBackdrop(context, 9001, true)
        HomeWidgets.setPage(context, 9001, 2)
        HomeWidgets.setBackdrop(context, 9002, false)
        try {
            // The new id of one widget is the old id of the other.
            HomeWidgets.restore(context, intArrayOf(9001, 9002), intArrayOf(9002, 9003))
            assertTrue(HomeWidgets.backdrop(context, 9002))
            assertEquals(2, HomeWidgets.page(context, 9002))
            assertFalse(HomeWidgets.backdrop(context, 9003))
            assertFalse(HomeWidgets.backdrop(context, 9001))
        } finally {
            HomeWidgets.forget(context, intArrayOf(9001, 9002, 9003))
        }
        assertTrue(HomeWidgets.store(context).all.keys.none { it.endsWith("-9002") || it.endsWith("-9003") })
    }

    /**
     * The widget picker cannot run the widget, so it shows a saved picture of one with made-up data.
     * When a design change fails this, copy the new pictures from the app's files directory.
     */
    @Test fun pickerPreviewsShowTheWidgetsAsTheyAreNow() = onMain {
        val size = 349 to 102
        // The blobs take turns at each shape, so draw the same day every time.
        val now = LocalDateTime.of(2026, 12, 29, 15, 0).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
        val stale = mutableListOf<String>()
        for (dark in listOf(false, true)) for (widget in listOf(stats, starter)) {
            val name = if (widget is DayStatsWidget) "day_stats_preview" else "timer_starter_preview"
            val on = themed(dark, dpi = 320)
            val saved = facts(asleep = widget is TimerStarterWidget, dark = dark, now = now)
            val panel = lay(build(widget, saved, size, on = on, now = now), size, on)
            panel.all().filterIsInstance<Chronometer>().forEach { it.stop(); it.text = "24:18" }
            lay(panel, size, 2f)
            val drawn = draw(panel)
            context.openFileOutput("$name-${if (dark) "night" else "day"}.webp", Context.MODE_PRIVATE)
                .use { drawn.compress(Bitmap.CompressFormat.WEBP_LOSSLESS, 100, it) }
            val id = if (widget is DayStatsWidget) R.drawable.day_stats_preview else R.drawable.timer_starter_preview
            val kept = (on.getDrawable(id) as BitmapDrawable).bitmap.copy(Bitmap.Config.ARGB_8888, false)
            assertEquals(drawn.width to drawn.height, kept.width to kept.height)
            var difference = 0L
            for (x in 0 until drawn.width step 3) for (y in 0 until drawn.height step 3) {
                val (a, b) = drawn.getPixel(x, y) to kept.getPixel(x, y)
                difference += abs(Color.red(a) - Color.red(b)) + abs(Color.green(a) - Color.green(b)) + abs(Color.blue(a) - Color.blue(b)) + abs(Color.alpha(a) - Color.alpha(b))
            }
            val average = difference.toFloat() / (drawn.width / 3 * (drawn.height / 3) * 4)
            if (average >= 2) stale += "$name ${if (dark) "night" else "day"} differs by $average"
        }
        assertEquals(emptyList<String>(), stale)
    }

    /** Not an assertion. Saves every size for comparing with the mockup by eye. */
    @Test fun contactSheet() = onMain {
        for (dark in listOf(false, true)) {
            val on = themed(dark)
            val saved = facts(asleep = true, pausedFeed = true, dark = dark)
            val usual = facts(dark = dark)
            val panels = statSizes.map { lay(build(stats, usual, it), it, on) } +
                statSizes.take(5).map { lay(build(stats, saved, it, backdrop = true), it, on) } +
                starterSizes.map { lay(build(starter, saved, it, taps = listOf(logged(true))), it, on) } +
                starterSizes.map { lay(build(starter, usual, it, taps = listOf(logged(false))), it, on) } +
                starterSizes.take(5).map { lay(build(starter, usual, it, backdrop = true), it, on) } +
                listOf(lay(build(stats, usual, 276 to 102, locked = true), 276 to 102, on), lay(build(starter, usual, 276 to 102, locked = true), 276 to 102, on))
            val sheet = createBitmap((1500 * density).toInt(), (2100 * density).toInt())
            val canvas = Canvas(sheet).apply { drawColor(if (dark) Color.rgb(74, 82, 76) else Color.rgb(163, 171, 155)) }
            var x = 0f
            var y = 0f
            var row = 0
            for (panel in panels) {
                if (x + panel.width > sheet.width) {
                    x = 0f
                    y += row + 16 * density
                    row = 0
                }
                canvas.drawBitmap(draw(panel), x, y, null)
                x += panel.width + 16 * density
                row = maxOf(row, panel.height)
            }
            context.openFileOutput("widgets-${if (dark) "dark" else "light"}.png", Context.MODE_PRIVATE)
                .use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    /** Not an assertion. A feed from today, a Done and a diaper from another day that were not saved, from 4 by 1 to the narrowest sizes. */
    @Test fun failureSheet() = onMain {
        val sizes = listOf(349 to 102, 203 to 102, 130 to 102, 130 to 64, 203 to 220)
        val sheet = createBitmap((1060 * density).toInt(), (480 * density).toInt())
        val canvas = Canvas(sheet)
        for ((row, dark) in listOf(false, true).withIndex()) {
            canvas.save()
            canvas.translate(0f, row * 240 * density)
            canvas.clipRect(0f, 0f, sheet.width.toFloat(), 240 * density)
            canvas.drawColor(if (dark) Color.rgb(28, 32, 30) else Color.rgb(163, 171, 155))
            var x = 10 * density
            val timer = Tap("sleep", "secret-scope", Op.FINISH, now - 60_000, ID, "x", lasting = false, answer = false)
            val taps = listOf(timer, logged(false).copy(kind = "feed"), logged(false).copy(at = now - 30 * 3_600_000L))
            for (size in sizes) {
                val panel = lay(build(starter, facts(asleep = true, dark = dark), size, taps = taps), size, themed(dark))
                canvas.drawBitmap(draw(panel), x, 10 * density, null)
                x += panel.width + 10 * density
            }
            canvas.restore()
        }
        context.openFileOutput("widgets-failed.png", Context.MODE_PRIVATE).use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private companion object {
        const val ID = "00000000-0000-4000-8000-000000000001"
    }
}
