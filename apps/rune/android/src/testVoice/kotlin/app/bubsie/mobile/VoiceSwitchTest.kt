package app.bubsie.mobile

import android.app.Activity
import android.app.AlarmManager
import android.app.NotificationManager
import android.os.Looper
import com.google.mlkit.genai.common.DownloadStatus
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.launch
import org.json.JSONArray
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

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class VoiceSwitchTest {
    private class DownloadingClient : NanoClient {
        var downloads = 0
        var closed = false
        override suspend fun status() = Nano.Status.DOWNLOADABLE
        override fun download() = flow<DownloadStatus> {
            downloads++
            awaitCancellation()
        }
        override suspend fun generate(request: NanoRequest) = error("Unexpected inference")
        override fun close() { closed = true }
    }

    private val app get() = RuntimeEnvironment.getApplication() as VoiceApplication
    private val scope = CoroutineScope(Dispatchers.Main)
    private val functions = mutableListOf<Boolean>()
    private val client = DownloadingClient()
    private val timerShown get() = app.getSystemService(NotificationManager::class.java)
        .activeNotifications.any { it.tag == "one/feed" }
    private val reminders get() = shadowOf(app.getSystemService(AlarmManager::class.java)).scheduledAlarms.size
    private val saved = JSONObject("""{"receipts":[],"replayPending":false,
        "timers":{"one/feed":{"baby":"Robin","title":"Feed","side":"Left","start":1000,"elapsed":null,
            "liveUpdate":false,"finish":"f","toggle":"t","switch":null}},
        "voice":{"scope":"account-server-child","family":"one","baby":"Robin","otherNames":[],
            "night":false,"sleepActive":false,"sleep":"a","pump":"b","diaper":"c","feed":"d"}}""")
        .put("reminders", JSONObject().put("silent", false)
            .put("items", JSONObject().put("one/feed", System.currentTimeMillis() + 3_600_000)))
        .toString()

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()
    private fun publish(data: String) { Controls.update(data); idle() }

    @Before fun allowConnectedAppsDuringADownload() {
        Controls.app = app
        WidgetCore.core = object : Core {
            override fun tokens() = sharedDesign
            override fun present(facts: String?, now: Long, seen: Long, hidden: Boolean) = error("Unexpected widget")
        }
        TimerNotifications(app).createChannel()
        Reminders(app).createChannel()
        app.enableFunctions = { functions += it }
        app.createNano = { client }
        publish(JSONObject().put("receipts", JSONArray()).put("replayPending", false).toString())
        publish(saved)
        scope.launch { app.setConnected(app.selection!!, true) }
        val settings = app.nano.observe(scope) {}
        idle()
        app.nano.check(download = true)
        idle()
        settings.cancel()
        idle()
        assertTrue(app.connectedTo(app.selection!!))
        assertEquals(true, functions.last())
        assertEquals(1, client.downloads)
        assertFalse(client.closed)
        assertTrue(timerShown)
        assertEquals(1, reminders)
    }

    private fun assertVoiceStopped(target: Selection) {
        assertNull(app.selection)
        assertFalse(app.permitted(target))
        assertFalse(app.connectedTo(target))
        assertEquals(false, functions.last())
        assertTrue(client.closed)
    }

    @Test fun anImmediateStopKeepsTimersAndRemindersAndCanBeUndone() {
        val target = app.selection!!
        Controls.stopVoice()
        idle()
        assertVoiceStopped(target)
        assertTrue(timerShown)
        assertEquals(1, reminders)
        publish(saved)
        assertTrue(target.same(app.selection))
        assertFalse(app.connectedTo(target))
        assertEquals(false, functions.last())
    }

    @Test fun aSavedOffStopsVoiceButLosingTheChildKeepsTheDownload() {
        val target = app.selection!!
        publish(JSONObject(saved).put("voice", JSONObject.NULL).toString())
        assertFalse(app.connectedTo(target))
        assertFalse(client.closed)
        publish(JSONObject(saved).put("voice", false).toString())
        assertVoiceStopped(target)
        assertTrue(timerShown)
    }

    @Test fun turningVoiceOffClosesAskBubsie() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val dialog = AskDialog(activity, app, app.selection!!, app.nano, { error("Not expected") }) {}
        dialog.show()
        idle()
        publish(JSONObject(saved).put("voice", false).toString())
        dialog.updated(app.selection)
        idle()
        assertFalse(dialog.isShowing)
    }
}
