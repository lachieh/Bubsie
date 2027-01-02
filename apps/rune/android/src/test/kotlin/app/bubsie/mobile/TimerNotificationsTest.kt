package app.bubsie.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.text.format.DateFormat
import androidx.core.app.NotificationCompat
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.util.Date

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TimerNotificationsTest {
    private val app: Context get() = RuntimeEnvironment.getApplication()
    private val manager get() = app.getSystemService(NotificationManager::class.java)
    private val tag = "one/feed"
    private val start = System.currentTimeMillis() - 120_000L
    private val timers = JSONObject()
    private val state = JSONObject().put("timers", timers)
    private var allowed = true
    private val notifications get() = TimerNotifications(app) { allowed }

    private fun timer(scope: String, id: String = "a", paused: Boolean = false): JSONObject {
        val prefix = "$scope/$id/" + if (paused) "paused" else "live"
        return JSONObject().put("baby", "River").put("title", "Feed").put("side", "Left")
            .put("start", start).put("elapsed", if (paused) "2:00" else JSONObject.NULL)
            .put("liveUpdate", !paused).put("finish", "$prefix/finish")
            .put("toggle", if (paused) "$prefix/resume" else "$prefix/pause")
            .put("switch", if (paused) JSONObject.NULL else "$prefix/switch")
    }

    @Before fun setup() {
        notifications.createChannel()
        timers.put(tag, timer(tag))
    }

    private fun render(locked: Boolean = false): Notification {
        notifications.render(state, locked)
        return manager.activeNotifications.single { it.tag == tag }.notification
    }

    private fun commands(notification: Notification) = notification.actions.map {
        val intent = shadowOf(it.actionIntent).savedIntent
        assertEquals(TimerReceiver::class.java.name, intent.component!!.className)
        assertTrue(it.actionIntent.isImmutable)
        intent.action
    }

    @Test fun promotionUpdatesOneStopwatchAndKeepsActionsBoundToTheRightSegment() {
        val live = render()
        assertTrue(NotificationCompat.isRequestPromotedOngoing(live))
        assertTrue(live.flags and Notification.FLAG_ONGOING_EVENT != 0)
        assertTrue(live.flags and Notification.FLAG_ONLY_ALERT_ONCE != 0)
        assertEquals(0, live.flags and (Notification.FLAG_GROUP_SUMMARY or Notification.FLAG_FOREGROUND_SERVICE))
        assertEquals("River · Feed · Left", live.extras.getString(Notification.EXTRA_TITLE))
        assertEquals(Notification.CATEGORY_STOPWATCH, live.category)
        assertEquals(start, live.`when`)
        assertTrue(live.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertEquals(0, live.extras.getInt(Notification.EXTRA_PROGRESS_MAX))
        assertFalse(live.extras.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE))
        assertEquals(listOf("finish", "pause", "switch").map { "$tag/a/live/$it" }, commands(live))

        timers.put(tag, timer(tag, paused = true))
        val paused = render()
        assertFalse(NotificationCompat.isRequestPromotedOngoing(paused))
        assertFalse(paused.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertEquals("Paused · 2:00", paused.extras.getString(Notification.EXTRA_TEXT))
        assertEquals(listOf("finish", "resume").map { "$tag/a/paused/$it" }, commands(paused))

        timers.put(tag, timer(tag, "b"))
        val resumed = render()
        assertTrue(NotificationCompat.isRequestPromotedOngoing(resumed))
        assertEquals("$tag/b/live/finish", commands(resumed).first())
        assertEquals(1, manager.activeNotifications.single().id)
    }

    private fun assertRedacted(n: Notification) {
        assertEquals("Bubsie timer", n.extras.getString(Notification.EXTRA_TITLE))
        assertFalse(n.extras.getString(Notification.EXTRA_TEXT).orEmpty().contains("Started"))
        assertFalse(n.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertFalse(n.extras.getBoolean(Notification.EXTRA_SHOW_WHEN))
        assertEquals(0L, n.`when`)
        assertNull(NotificationCompat.getShortCriticalText(n))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(n))
    }

    @Test fun unlockedChipUsesTheChronometerAndLockedNotificationsAreRedacted() {
        val live = render()
        assertEquals(Notification.VISIBILITY_PRIVATE, live.visibility)
        assertNull(NotificationCompat.getShortCriticalText(live))
        assertTrue(live.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertRedacted(live.publicVersion)
        assertRedacted(render(locked = true))
        state.put("multiple", true)
        val ambiguous = render(locked = true)
        assertTrue(ambiguous.actions.isNullOrEmpty())
        assertEquals("Unlock to manage timers", ambiguous.extras.getString(Notification.EXTRA_TEXT))

        state.put("lockScreenDetails", true)
        val public = render(locked = true)
        assertEquals(Notification.VISIBILITY_PUBLIC, public.visibility)
        assertTrue(NotificationCompat.isRequestPromotedOngoing(public))
        assertNull(NotificationCompat.getShortCriticalText(public))
        assertTrue(public.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertRedacted(public.publicVersion)
    }

    @Test fun promotionSettingsAndCaregiverChangesLeaveTheOrdinaryTimerUsable() {
        allowed = false
        val ordinary = render()
        assertTrue(notifications.enabled(state))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(ordinary))
        assertEquals(start, ordinary.`when`)
        allowed = true
        assertTrue(NotificationCompat.isRequestPromotedOngoing(render()))
        timers.getJSONObject(tag).put("liveUpdate", false)
        val other = render()
        assertFalse(NotificationCompat.isRequestPromotedOngoing(other))
        assertEquals(commands(ordinary), commands(other))
        assertNull(NotificationCompat.getShortCriticalText(other))
        assertEquals(1, manager.activeNotifications.size)
    }

    @Test fun lowPriorityAndBlockedNotificationsRespectAndroidSettings() {
        fun importance(value: Int) =
            manager.createNotificationChannel(NotificationChannel("ongoing_care_timers", "Care timers", value))
        importance(NotificationManager.IMPORTANCE_MIN)
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        importance(NotificationManager.IMPORTANCE_NONE)
        assertFalse(notifications.enabled(state))
        notifications.render(state, false)
        assertTrue(manager.activeNotifications.isEmpty())
    }

    @Test fun disablingAllNotificationsRemovesActiveTimers() {
        render()
        shadowOf(manager).setNotificationsEnabled(false)
        assertFalse(notifications.enabled(state))
        notifications.render(state, false)
        assertTrue(manager.activeNotifications.isEmpty())
    }

    @Test fun timersStaySilentEvenWhenNightModeIsOff() {
        state.put("reminders", JSONObject().put("silent", true))
        val live = render()
        assertEquals(Notification.GROUP_ALERT_SUMMARY, live.groupAlertBehavior)
        assertTrue(NotificationCompat.isRequestPromotedOngoing(live))
        assertEquals(Notification.GROUP_ALERT_SUMMARY, render(locked = true).groupAlertBehavior)
        state.getJSONObject("reminders").put("silent", false)
        assertEquals(Notification.GROUP_ALERT_SUMMARY, render().groupAlertBehavior)
    }

    @Test fun sleepingShowsSleepIconAndTheAreaSettingMovesOneSilentTimerWithoutStoppingIt() {
        timers.getJSONObject(tag).put("kind", "sleep")
        val live = render()
        assertEquals(R.drawable.ic_sleep, live.smallIcon.resId)
        assertEquals(R.drawable.ic_timer, live.publicVersion.smallIcon.resId)
        assertNull(NotificationCompat.getShortCriticalText(live))
        state.put("statusBar", false)
        val area = render()
        assertNotEquals(live.channelId, area.channelId)
        assertEquals(NotificationManager.IMPORTANCE_MIN, manager.getNotificationChannel(area.channelId).importance)
        assertEquals(Notification.GROUP_ALERT_SUMMARY, area.groupAlertBehavior)
        assertFalse(NotificationCompat.isRequestPromotedOngoing(area))
        assertTrue(area.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertEquals(start, area.`when`)
        assertEquals(commands(live), commands(area))
        assertEquals(1, manager.activeNotifications.size)
        state.put("statusBar", true)
        assertTrue(NotificationCompat.isRequestPromotedOngoing(render()))
    }

    @Test fun partnerShowsOriginalLocalStartAndUpdatesTheSameNotificationAfterSync() {
        val partner = timer(tag).put("liveUpdate", false).put("canPin", true).put("pinOffer", "one")
        timers.put(tag, partner)
        val first = render()
        val time = DateFormat.getTimeFormat(app).format(Date(start))
        assertEquals("Active · Started at $time", first.extras.getString(Notification.EXTRA_TEXT))
        assertTrue(first.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(first))

        val corrected = start - 90_000L
        partner.put("start", corrected).put("side", "Right")
        val synced = render()
        assertEquals(1, manager.activeNotifications.size)
        assertEquals("River · Feed · Right", synced.extras.getString(Notification.EXTRA_TITLE))
        assertEquals(corrected, synced.`when`)
        val newTime = DateFormat.getTimeFormat(app).format(Date(corrected))
        assertEquals("Active · Started at $newTime", synced.extras.getString(Notification.EXTRA_TEXT))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(synced))
        assertRedacted(synced.publicVersion)
        assertRedacted(render(locked = true))

        for ((bar, liveUpdates) in listOf(false to true, true to false)) {
            state.put("statusBar", bar)
            allowed = liveUpdates
            val ordinary = render()
            assertEquals("Active · Started at $newTime", ordinary.extras.getString(Notification.EXTRA_TEXT))
            assertTrue(ordinary.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
            assertEquals(BubsieActivity::class.java.name, shadowOf(ordinary.contentIntent).savedIntent.component!!.className)
        }
    }

    @Test fun tappingAPartnerNotificationOpensBubsieWithoutEnablingPinning() {
        fun remote(scope: String, id: String) = timer(scope, id).put("liveUpdate", false)
            .put("canPin", true).put("pinOffer", scope)
        val other = "two/feed"
        timers.put(tag, remote(tag, "a"))
        timers.put(other, remote(other, "b"))
        val first = render()
        fun second() = manager.activeNotifications.single { it.tag == other }.notification
        assertNotEquals(first.contentIntent, second().contentIntent)
        assertTrue(first.contentIntent.isImmutable)
        val open = shadowOf(first.contentIntent).savedIntent
        assertEquals(OpenPartnerTimer::class.java.name, open.component!!.className)
        assertFalse(app.packageManager.getActivityInfo(open.component!!, 0).exported)
        val screen = Robolectric.buildActivity(OpenPartnerTimer::class.java, open).create().get()
        assertTrue(screen.isFinishing)
        assertEquals(BubsieActivity::class.java.name, shadowOf(screen).nextStartedActivity.component!!.className)

        assertEquals("$tag/a/live/finish", open.action)
        assertEquals(first.contentIntent, render(locked = true).contentIntent)
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(second()))
        assertEquals(2, manager.activeNotifications.size)
        timers.getJSONObject(tag).remove("pinOffer")
        val declined = render()
        assertEquals(BubsieActivity::class.java.name, shadowOf(declined.contentIntent).savedIntent.component!!.className)
        assertFalse(NotificationCompat.isRequestPromotedOngoing(declined))
    }

    @Test fun backgroundSyncPinsOnlyAfterOptInAndHonorsUnpinUntilTheNextInterval() {
        fun partner(id: String) = timer(tag, id).put("liveUpdate", false).put("canPin", true)
            .put("autoPin", true)
        timers.put(tag, partner("a"))
        val first = render()
        assertTrue(NotificationCompat.isRequestPromotedOngoing(first))
        assertEquals(start, first.`when`)
        assertRedacted(render(locked = true))
        val unpin = render().actions.single { it.title == "Unpin" }
        TimerPin().onReceive(app, shadowOf(unpin.actionIntent).savedIntent)
        timers.put(tag, partner("a").put("start", start - 30_000L))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        timers.put(tag, partner("b"))
        assertTrue(NotificationCompat.isRequestPromotedOngoing(render()))
        assertEquals(1, manager.activeNotifications.size)
        allowed = false
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        allowed = true
        state.put("statusBar", false)
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        state.put("statusBar", true)
        timers.put(tag, partner("b").put("autoPin", false))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        assertTrue(render().extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
    }

    @Test fun manualPinExpiresWithTheInterval() {
        fun remote(id: String) = timer(tag, id).put("liveUpdate", false).put("canPin", true)
        fun tap(label: String) {
            val action = render().actions.single { it.title == label }
            val intent = shadowOf(action.actionIntent).savedIntent
            assertTrue(action.actionIntent.isImmutable)
            assertEquals(TimerPin::class.java.name, intent.component!!.className)
            TimerPin().onReceive(app, intent)
        }
        timers.put(tag, remote("a"))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        tap("Pin")
        assertTrue(NotificationCompat.isRequestPromotedOngoing(render()))
        assertRedacted(render(locked = true))
        tap("Unpin")
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        tap("Pin")
        timers.put(tag, remote("b"))
        assertFalse(NotificationCompat.isRequestPromotedOngoing(render()))
        state.put("statusBar", false)
        assertFalse(render().actions.any { it.title == "Pin" })
    }

    @Test fun stoppingAPartnerTimerClearsOnlyItsNotificationAndPinInEitherMode() {
        val sleep = "two/sleep"
        val remote = timer(sleep).put("kind", "sleep").put("title", "Sleep")
            .put("liveUpdate", false).put("canPin", true)
        for (bar in listOf(true, false)) {
            state.put("statusBar", bar)
            timers.put(sleep, remote)
            render()
            fun posted() = manager.activeNotifications.single { it.tag == sleep }.notification
            assertTrue(posted().flags and Notification.FLAG_ONGOING_EVENT != 0)
            if (bar) {
                val pin = posted().actions.single { it.title == "Pin" }
                TimerPin().onReceive(app, shadowOf(pin.actionIntent).savedIntent)
                render()
                assertTrue(NotificationCompat.isRequestPromotedOngoing(posted()))
            }
            timers.remove(sleep)
            render(locked = true)
            render()
            assertEquals(tag, manager.activeNotifications.single().tag)
            timers.put(sleep, remote)
            render()
            assertFalse(NotificationCompat.isRequestPromotedOngoing(posted()))
            timers.remove(sleep)
            timers.remove(tag)
            notifications.render(state, false)
            assertTrue(manager.activeNotifications.isEmpty())
            timers.put(tag, timer(tag))
        }
    }

    @Test fun dismissalSurvivesRedrawAndOnlyAppliesToOneBabysCurrentSegment() {
        val second = "two/feed"
        timers.put(second, timer(second))
        val live = render()
        assertEquals(setOf(tag, second), manager.activeNotifications.map { it.tag }.toSet())
        manager.cancel(tag, 1)
        val deleted = shadowOf(live.deleteIntent).savedIntent
        assertEquals(TimerDismissal::class.java.name, deleted.component!!.className)
        assertTrue(live.deleteIntent.isImmutable)
        TimerDismissal().onReceive(app, deleted)
        notifications.render(state, true)
        notifications.render(state, false)
        assertEquals(second, manager.activeNotifications.single().tag)

        timers.remove(second)
        timers.put(tag, timer(tag, "b"))
        assertTrue(NotificationCompat.isRequestPromotedOngoing(render()))
        assertEquals(tag, manager.activeNotifications.single().tag)
        timers.remove(tag)
        notifications.render(state, false)
        assertTrue(manager.activeNotifications.isEmpty())
        timers.put(tag, timer(tag))
        render()
        notifications.render(JSONObject(), false)
        assertTrue(manager.activeNotifications.isEmpty())
    }

    @Test @Config(sdk = [26, 34])
    fun olderAndroidKeepsItsOrdinaryOngoingTimer() {
        TimerNotifications(app).render(state, false)
        val n = manager.activeNotifications.single().notification
        assertFalse(NotificationCompat.isRequestPromotedOngoing(n))
        assertTrue(n.flags and Notification.FLAG_ONGOING_EVENT != 0)
        assertTrue(n.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertEquals(3, n.actions.size)
    }
}
