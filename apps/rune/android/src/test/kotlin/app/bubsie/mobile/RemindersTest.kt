package app.bubsie.mobile

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class RemindersTest {
    private val app: Context get() = RuntimeEnvironment.getApplication()
    private val manager get() = app.getSystemService(NotificationManager::class.java)
    private val alarms get() = app.getSystemService(AlarmManager::class.java)
    private val scheduled get() = shadowOf(alarms).scheduledAlarms
    private val reminders get() = Reminders(app)
    private val key = "one/feed"
    private val at = System.currentTimeMillis() + 3_600_000
    private val items = JSONObject().put(key, at)
    private val snapshot = JSONObject().put("items", items).put("silent", false)

    @Before fun setup() {
        reminders.createChannel()
        reminders.update(snapshot, true)
    }

    @Test fun adjustsOnlyTheChangedAlarmAndRejectsAStaleBroadcast() {
        val original = scheduled.single()
        assertEquals(at, original.triggerAtMs)
        assertEquals(0L, original.intervalMs)
        assertTrue(original.isAllowWhileIdle)
        val operation = requireNotNull(original.operation)
        assertTrue(operation.isImmutable)
        val intent = shadowOf(operation).savedIntent
        assertEquals(ReminderReceiver::class.java.name, intent.component!!.className)
        assertEquals(key, intent.action)
        assertEquals(at, intent.getLongExtra("at", 0))
        items.put("two/feed", at).put(key, at + 60_000)
        reminders.update(snapshot, false)
        reminders.update(snapshot, false)
        assertEquals(listOf(at, at + 60_000), scheduled.map { it.triggerAtMs }.sorted())
        reminders.deliver(key, at, at)
        assertTrue(manager.activeNotifications.isEmpty())
        items.remove(key)
        reminders.update(snapshot, false)
        assertEquals(at, scheduled.single().triggerAtMs)
        reminders.deliver(key, at + 60_000, at + 60_000)
        assertTrue(manager.activeNotifications.isEmpty())
    }

    @Test fun reschedulesAfterBootWithoutReplayingPastReminders() {
        items.put("two/sleep", 1)
        reminders.update(snapshot, false)
        alarms.cancel(requireNotNull(scheduled.single().operation))
        ReminderReceiver().onReceive(app, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertEquals(at, scheduled.single().triggerAtMs)
        reminders.deliver(key, at, at)
        val posted = manager.activeNotifications.single()
        assertEquals("Feeding reminder", posted.notification.extras.getString(Notification.EXTRA_TITLE))
        assertEquals("Bubsie reminder", posted.notification.publicVersion.extras.getString(Notification.EXTRA_TITLE))
        manager.cancel(posted.tag, posted.id)
        reminders.deliver(key, at, at)
        assertTrue(manager.activeNotifications.isEmpty())
    }

    @Test fun nightModeSilencesAnExistingReminderAndLogoutClearsIt() {
        reminders.update(snapshot.put("silent", true), false)
        reminders.deliver(key, at, at)
        val posted = manager.activeNotifications.single().notification
        assertEquals(Notification.GROUP_ALERT_SUMMARY, posted.groupAlertBehavior)
        assertNull(posted.sound)
        assertNull(posted.vibrate)
        items.remove(key)
        reminders.update(snapshot, false)
        assertTrue(scheduled.isEmpty())
        assertTrue(manager.activeNotifications.isEmpty())
    }

    @Test fun reminderPermissionIsIndependentOfTimerPermission() {
        val timers = TimerNotifications(app)
        timers.createChannel()
        manager.createNotificationChannel(NotificationChannel("care_reminders", "Care reminders", NotificationManager.IMPORTANCE_NONE))
        assertTrue(timers.enabled(JSONObject()))
        assertFalse(reminders.enabled)
        reminders.deliver(key, at, at)
        assertTrue(manager.activeNotifications.isEmpty())
    }
}
