package app.bubsie.mobile

import android.app.Notification
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 36)
class TimerNotificationsDeviceTest {
    @Test fun androidAcceptsTheSilentSleepChronometerAsAPromotableNotification() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val notifications = TimerNotifications(context)
        val start = System.currentTimeMillis() - 746_000L
        val event = JSONObject("""
            {"kind":"sleep","title":"Sleep","baby":"River","start":$start,"liveUpdate":true,
             "finish":"test/sleep/a/live/finish","toggle":"test/sleep/a/live/pause"}
        """)
        val n = notifications.notification(JSONObject(), event, redact = false, ambiguous = false, allowLive = true)
        assertTrue(n.hasPromotableCharacteristics())
        assertEquals(R.drawable.ic_sleep, n.smallIcon.resId)
        assertTrue(n.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
        assertEquals(start, n.`when`)
        assertEquals(Notification.GROUP_ALERT_SUMMARY, n.groupAlertBehavior)
        assertFalse(n.publicVersion.extras.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER))
    }
}
