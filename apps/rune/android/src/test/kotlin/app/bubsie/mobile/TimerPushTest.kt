package app.bubsie.mobile

import android.content.Context
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.unifiedpush.android.connector.data.PublicKeySet
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TimerPushTest {
    private val app: Context get() = RuntimeEnvironment.getApplication()
    private val scope = "account family https://api.example.test"
    private val instance = "current"
    private val url = "https://api.example.test/upAbCdEf123456?up=1"

    @Before fun setup() {
        app.getSharedPreferences("timer-push", Context.MODE_PRIVATE).edit()
            .putString("scope", scope).putString("instance", instance).apply()
    }

    @Test fun onlyTheLocalNtfyTopicAndPublicKeysAreRegistered() {
        fun endpoint(value: String) = PushEndpoint(value, PublicKeySet("key", "auth"), false)
        val body = JSONObject(TimerPush.endpoint(app, instance, endpoint(url))!!)
        assertEquals("upAbCdEf123456", body.getString("topic"))
        assertEquals(scope, body.getString("scope"))
        assertEquals("key", body.getString("publicKey"))
        assertEquals("auth", body.getString("auth"))
        assertNull(TimerPush.endpoint(app, "old", endpoint(url)))
        assertEquals("server", TimerPush.endpoint(app, instance, endpoint(url.replace("api.example.test", "ntfy.sh"))))
        assertEquals("server", TimerPush.endpoint(app, instance, endpoint("$url&other=1")))
        assertNull(TimerPush.endpoint(app, instance, PushEndpoint(url, null, true)))
    }

    @Test fun onlyAnEncryptedRefreshForThisInstanceCanWakeTheApp() {
        val sync = PushMessage("sync".toByteArray(), true)
        assertTrue(TimerPush.accepts(app, instance, sync))
        assertFalse(TimerPush.accepts(app, "old", sync))
        assertFalse(TimerPush.accepts(app, instance, PushMessage(sync.content, false)))
        assertFalse(TimerPush.accepts(app, instance, PushMessage("finish".toByteArray(), true)))
    }

    @Test fun firebaseOnlyWakesForTheSelectedSenderAndCurrentRandomTopic() {
        val saved = app.getSharedPreferences("timer-fcm", Context.MODE_PRIVATE)
        saved.edit().putString("scope", scope).putString("sender", "123").putString("topic", "random").apply()
        val data = mapOf("sync" to "random")
        assertTrue(TimerMessaging.accepts(app, "123", data))
        assertFalse(TimerMessaging.accepts(app, "456", data))
        assertFalse(TimerMessaging.accepts(app, "123", data + ("action" to "finish")))
        assertFalse(TimerMessaging.accepts(app, "123", mapOf("sync" to "stale")))
        TimerMessaging.sync(app, JSONObject(), true)
        assertFalse(TimerMessaging.accepts(app, "123", data))
        assertFalse(TimerMessaging.accepts(app, null, emptyMap()))
    }
}
