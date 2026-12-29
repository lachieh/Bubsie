package app.bubsie.mobile

import android.app.AlarmManager
import android.app.KeyguardManager
import android.app.job.JobScheduler
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.PowerManager
import android.util.SizeF
import android.view.View
import android.view.ViewGroup
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowToast
import java.util.TimeZone

/** Taps as a launcher sends them, answers as Bubsie gives them, and what the widget then shows. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class WidgetPathTest {
    /** Stands in for the shared Rust app, which these tests cannot load. */
    private class Bubsie : Core {
        var scope: String? = "river"
        var current = true
        val timers = mutableMapOf<String, String>()
        val newest = mutableMapOf<String, String>()
        var startedAt = 0L

        override fun tokens(): String {
            val names = listOf("feed", "sleep", "diaper").flatMap { listOf("$it-100", "$it-500") } +
                listOf("surface", "surface-raised", "primary-500") + listOf(200, 300, 400, 600, 700, 800).map { "neutral-$it" }
            val colors = JSONObject().apply { names.forEach { put(it, -0x1000000) } }
            val icons = JSONObject().apply { listOf("feed", "sleep", "diaper", "lock", "check", "close", "undo").forEach { put(it, "M1 1L9 9") } }
            val shape = JSONArray(List(8) { .5 })
            return JSONObject().put("light", colors).put("dark", colors).put("icons", icons).put("shapes", JSONArray(listOf(shape))).toString()
        }

        override fun present(facts: String?, now: Long, seen: Long, hidden: Boolean): String {
            val scope = scope.takeUnless { hidden }
            fun stat(kind: String) = JSONObject().put("kind", kind).put("shape", 0).put("title", kind).put("value", "1")
                .put("since", JSONObject.NULL).put("detail", JSONObject.NULL).put("running", false).put("spoken", "$kind, 1")
            fun action(kind: String): JSONObject {
                val timer = timers[kind].takeIf { scope != null }
                val ready = scope != null && timer == null
                return JSONObject().put("kind", kind).put("name", kind).put("variant", "variant").put("running", "running")
                    .put("instant", kind == "diaper").put("last", newest[kind] ?: "older")
                    .put("start", if (ready) "$scope/$kind/last/log/x" else JSONObject.NULL)
                    .put("finish", if (ready) "$scope/$kind/{id}/live/finish" else JSONObject.NULL)
                    .put("undo", if (ready) "$scope/$kind/{id}/undo" else JSONObject.NULL)
                    .put("timer", timer?.let {
                        JSONObject().put("id", it).put("started", startedAt).put("elapsed_seconds", JSONObject.NULL).put("finish", "$scope/$kind/$it/live/finish")
                    } ?: JSONObject.NULL)
            }
            val kinds = listOf("feed", "sleep", "diaper")
            return JSONObject().put("scope", scope ?: JSONObject.NULL).put("baby", JSONObject.NULL).put("current", current)
                .put("dark", JSONArray(listOf(false, false))).put("next", now + 6 * 3_600_000L)
                .put("stats", JSONArray(kinds.map(::stat))).put("actions", JSONArray(kinds.map(::action))).toString()
        }
    }

    private val context: Context get() = RuntimeEnvironment.getApplication()
    private val manager get() = AppWidgetManager.getInstance(context)
    private val jobs get() = context.getSystemService(JobScheduler::class.java)
    private val bubsie = Bubsie()
    private var now = 1_800_000_000_000L
    private var published = 0
    private var crash: Throwable? = null
    private var widget = 0

    private fun place(type: Class<out HomeWidget>, layout: Int): Int {
        val id = shadowOf(manager).createWidget(type, layout)
        manager.updateAppWidgetOptions(id, Bundle().apply {
            putInt(AppWidgetManager.OPTION_APPWIDGET_HOST_CATEGORY, WIDGET_CATEGORY_HOME_SCREEN)
            putParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES, arrayListOf(SizeF(349f, 102f)))
        })
        return id
    }

    @Before fun start() {
        Thread.setDefaultUncaughtExceptionHandler { _, error -> crash = error }
        WidgetCore.core = bubsie
        HomeWidgets.clock = { now }
        widget = place(TimerStarterWidget::class.java, R.layout.timer_starter)
        publish()
    }

    @After fun nothingCrashedOrUsedAToast() {
        drawn()
        Thread.setDefaultUncaughtExceptionHandler(null)
        crash?.let { throw AssertionError("The widget crashed", it) }
        // Android drops these while notifications are off, so they must not carry news.
        assertEquals(0, ShadowToast.shownToastCount())
        for (id in manager.getAppWidgetIds(android.content.ComponentName(context, TimerStarterWidget::class.java))) {
            shadowOf(manager).getViewFor(id)
        }
        HomeWidgets.clock = System::currentTimeMillis
        HomeWidgets.redraw(context)
    }

    /** What Rune's thread does whenever its snapshot changes. */
    private fun publish() {
        CareWidget.exchange(context, "{\"scope\":\"x\",\"home\":{},\"n\":${published++}}", false)
        context.store().edit().putLong("observed", now).commit()
        drawn()
    }

    private fun drawn() = HomeWidgets.drawing.submit {}.get()

    private fun later(milliseconds: Long) {
        now += milliseconds
        // The alarm, which also covers a process that has since died.
        WidgetClock().onReceive(context, Intent(HomeWidgets.REFRESH))
        drawn()
    }

    private fun commands() = jobs.allPendingJobs.mapNotNull { it.extras.getString("command") }.filter { "?" in it }

    /** Taps a button and returns the command it sent, if any. */
    private fun tap(op: String, kind: String, id: String = "new"): String? {
        val before = commands()
        val data = Uri.parse("bubsie-timer://${bubsie.scope.orEmpty()}/$op/$kind/$id")
        TimerStarterWidget().onReceive(context, Intent("app.bubsie.mobile.TIMER_TAP", data))
        return (commands() - before.toSet()).singleOrNull()
    }

    private fun id(command: String) = Uri.parse(command).getQueryParameter("id")!!

    /** Bubsie saves its snapshot first, then answers. */
    private fun save(command: String, kind: String) {
        bubsie.newest[kind] = id(command)
        publish()
        answer(command, true)
    }

    private fun answer(command: String, done: Boolean) {
        jobs.allPendingJobs.filter { it.extras.getString("command") == command }.forEach { jobs.cancel(it.id) }
        TimerStarterWidget.answered(context, command, done)
        drawn()
    }

    private fun View.all(): List<View> = listOf(this) + ((this as? ViewGroup)?.let { group -> (0 until group.childCount).flatMap { group.getChildAt(it).all() } }.orEmpty())

    /** Everything the widget says about one kind. */
    private fun card(kind: String): String = shadowOf(manager).getViewFor(widget).all()
        .mapNotNull { it.contentDescription?.toString() }.filter { kind in it }.joinToString(" | ")

    private fun lock(locked: Boolean) = shadowOf(context.getSystemService(KeyguardManager::class.java)).setKeyguardLocked(locked)

    @Test fun anotherCaregiversDiaperDoesNotMakeYoursLookLost() {
        val command = tap("START", "diaper")!!
        assertTrue(card("diaper"), "Logged" in card("diaper"))
        save(command, "diaper")
        // Theirs is now the newest, inside the time for Undo.
        now += 4_000
        bubsie.newest["diaper"] = "theirs"
        publish()
        assertTrue(card("diaper"), "Logged" in card("diaper") && "Undo" in card("diaper"))
        later(5_000)
        assertFalse(card("diaper"), "Not saved" in card("diaper"))
    }

    @Test fun undoingInTheAppDoesNotLookLikeARefusal() {
        save(tap("START", "diaper")!!, "diaper")
        now += 3_000
        bubsie.newest.clear()
        publish()
        later(6_000)
        assertFalse(card("diaper"), "Not saved" in card("diaper"))
        assertNotNull(tap("START", "diaper"))
    }

    @Test fun aTimerThatNeverGotAnAnswerSaysSoWhenTheAppOpens() {
        val command = tap("START", "feed")!!
        assertTrue(card("feed"), "Done" in card("feed"))
        now += 21_000
        HomeWidgets.refreshSoon(context) // BubsieActivity.onResume
        drawn()
        assertTrue(card("feed"), "Not saved" in card("feed"))
        // Bubsie stops accepting it before the widget says that.
        val until = Uri.parse(command).getQueryParameter("until")!!.toLong()
        assertTrue(until < now - 1_000)
        assertNull(tap("START", "feed"))
        tap("DISMISS", "feed", id(command))
        assertFalse(card("feed"), "Not saved" in card("feed"))
    }

    @Test fun aLateAlarmStillReportsAnUnansweredTimerPromptly() {
        tap("START", "feed")!!
        val tapped = now
        // Android has frozen the process, so only alarms arrive, each as late as it may be.
        val alarms = shadowOf(context.getSystemService(AlarmManager::class.java))
        while ("Not saved" !in card("feed")) {
            val delay = alarms.scheduledAlarms.minOf { it.triggerAtMs } - now
            later(maxOf(5_000, if (delay > 10_000) delay * 7 / 4 else delay))
            assertTrue("${now - tapped} ms: ${card("feed")}", now - tapped <= 25_000 || "Not saved" in card("feed"))
        }
        assertTrue("${now - tapped} ms", now - tapped in 20_000..25_000)
    }

    @Test fun aDiaperRefusedLongAfterItsUndoIsReported() {
        val command = tap("START", "diaper")!!
        later(9_000)
        assertFalse(card("diaper"), "Logged" in card("diaper"))
        later(50 * 60_000)
        answer(command, false)
        assertTrue(card("diaper"), "Not saved" in card("diaper"))
        // It waits for a tap, and that tap does not log another.
        later(3_600_000)
        assertTrue(card("diaper"), "Not saved" in card("diaper"))
        assertNull(tap("DISMISS", "diaper", id(command)))
        assertNull(tap("START", "diaper"))
        now += 2_000
        assertNotNull(tap("START", "diaper"))
    }

    @Test fun aRefusalIsReportedAfterChoosingAnotherBaby() {
        val command = tap("START", "diaper")!!
        bubsie.scope = "juniper"
        publish()
        assertFalse(card("diaper"), "Logged" in card("diaper"))
        answer(command, false)
        assertTrue(card("diaper"), "Not saved" in card("diaper"))
    }

    @Test fun aLoggedDiaperIsSentAgainWhenItsJobIsLost() {
        val command = tap("START", "diaper")!!
        later(10_000)
        assertEquals(listOf(command), commands())
        jobs.cancelAll() // A reboot does this.
        later(5_000)
        assertEquals(emptyList<String>(), commands())
        later(6_000)
        assertEquals(listOf(command), commands())
        save(command, "diaper")
        later(600_000)
        assertEquals(emptyList<String>(), commands())
    }

    @Test fun aDiaperNobodyEverAnsweredIsReportedInTheEnd() {
        val command = tap("START", "diaper")!!
        later(23 * 3_600_000L)
        assertFalse(card("diaper"), "Not saved" in card("diaper"))
        later(2 * 3_600_000L)
        assertTrue(card("diaper"), "Not saved" in card("diaper"))
        val until = Uri.parse(command).getQueryParameter("until")!!.toLong()
        assertTrue(until < now)
        later(13 * 3_600_000L)
        assertFalse(card("diaper"), "Not saved" in card("diaper"))
    }

    @Test fun doneBeforeBubsieAnswersSendsTheWholeTimer() {
        val start = tap("START", "sleep")!!
        now += 5_000
        val done = tap("FINISH", "sleep", id(start))!!
        assertEquals(id(start), id(done))
        assertEquals("$now", Uri.parse(done).getQueryParameter("end"))
        // Its start was refused, which the parent no longer needs to hear about.
        answer(start, false)
        assertFalse(card("sleep"), "Not saved" in card("sleep"))
        answer(done, false)
        assertTrue(card("sleep"), "Not saved" in card("sleep"))
    }

    @Test fun anUndoThatFailedIsReported() {
        val command = tap("START", "diaper")!!
        now += 2_000
        val undo = tap("UNDO", "diaper", id(command))!!
        // The start's own answer comes too late to matter.
        answer(command, true)
        assertFalse(card("diaper"), "Logged" in card("diaper"))
        answer(undo, false)
        assertTrue(card("diaper"), "Not undone" in card("diaper"))
    }

    @Test fun aTimerThatWouldNotStopSaysSoOnItsCard() {
        bubsie.timers["sleep"] = "nap"
        bubsie.startedAt = now - 60_000
        publish()
        val done = tap("FINISH", "sleep", "nap")!!
        assertFalse(card("sleep"), "Done" in card("sleep"))
        later(21_000)
        assertTrue(card("sleep"), "Done" in card("sleep") && "Still on" in card("sleep"))
        // It got through after all, or someone else stopped it.
        answer(done, true)
        bubsie.timers.clear()
        publish()
        assertFalse(card("sleep"), "Still on" in card("sleep") || "Not saved" in card("sleep"))
    }

    @Test fun someoneElsesTimerReplacesAStartThatWasRefused() {
        val command = tap("START", "feed")!!
        bubsie.timers["feed"] = "theirs"
        bubsie.startedAt = now - 60_000
        publish()
        answer(command, false)
        assertFalse(card("feed"), "Not saved" in card("feed"))
        bubsie.timers.clear()
        publish()
        assertFalse(card("feed"), "Not saved" in card("feed"))
    }

    @Test fun aFailureIsHiddenWhileLockedAndBackAfterwards() {
        val command = tap("START", "diaper")!!
        answer(command, false)
        lock(true)
        HomeWidgets.refresh(context)
        assertEquals("", card("Not saved"))
        assertEquals("", card("diaper"))
        lock(false)
        HomeWidgets.refresh(context)
        assertTrue(card("diaper"), "Not saved" in card("diaper"))
    }

    @Test fun aLockedWidgetIsDrawnOnceUntilItsSizeChanges() {
        lock(true)
        HomeWidgets.refresh(context)
        val first = shadowOf(manager).getViewFor(widget).all().first { it.id == R.id.start }
        repeat(3) { later(60_000) }
        assertSame(first, shadowOf(manager).getViewFor(widget).all().first { it.id == R.id.start })
        HomeWidgets.redraw(context)
        assertNotSame(first, shadowOf(manager).getViewFor(widget).all().first { it.id == R.id.start })
        lock(false)
        HomeWidgets.refresh(context)
        assertNotEquals("", card("diaper"))
    }

    @Test fun anOldCopyOrANewTimeZoneAsksForAnother() {
        fun asked() = jobs.allPendingJobs.any { it.extras.getString("command") == "refresh" }.also { jobs.cancelAll() }
        val zone = TimeZone.getDefault()
        try {
            later(20 * 60_000)
            assertFalse(asked())
            later(6 * 60_000)
            assertTrue(asked())
            publish()
            now += 120_000
            TimeZone.setDefault(TimeZone.getTimeZone("Asia/Kathmandu"))
            // Not while locked. The copy is still for the old zone afterwards.
            lock(true)
            WidgetClock().onReceive(context, Intent(Intent.ACTION_TIMEZONE_CHANGED))
            assertFalse(asked())
            lock(false)
            HomeWidgets.refresh(context)
            assertTrue(asked())
            publish()
            now += 120_000
            HomeWidgets.refresh(context)
            assertFalse(asked())
            bubsie.current = false
            HomeWidgets.refresh(context)
            assertTrue(asked())
        } finally {
            TimeZone.setDefault(zone)
        }
    }
}
