package app.bubsie.mobile

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInfo
import android.os.Bundle
import android.os.Looper
import android.provider.Settings
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.ProgressBar
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.mlkit.genai.common.DownloadStatus
import com.google.mlkit.genai.common.GenAiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowSpeechRecognizer

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class NanoSettingsTest {
    private val context: Context get() = RuntimeEnvironment.getApplication()
    private val prefs get() = context.getSharedPreferences("nano-test", Context.MODE_PRIVATE)
    private val client = DownloadFixture()

    private class DownloadFixture : NanoClient {
        var available = Nano.Status.DOWNLOADABLE
        var downloads = 0
        var checks = 0
        var closed = false
        var predict: suspend (NanoRequest) -> Prediction? = { error("Unexpected inference") }
        val events = Channel<DownloadStatus>(Channel.UNLIMITED)
        override suspend fun status(): Nano.Status {
            checks++
            return available
        }
        override fun download() = events.receiveAsFlow().also { downloads++ }
        override suspend fun generate(request: NanoRequest) = predict(request)
        override fun close() { closed = true }
    }

    @Test fun aCompatibleModelArrivingBeforeTheTapSkipsTheDownload() = runTest {
        val model = NanoController(this, prefs) { client }
        model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        assertEquals(NanoState.Downloadable, model.current)
        client.available = Nano.Status.READY
        model.check(download = true)
        testScheduler.runCurrent()
        assertEquals(NanoState.Ready, model.current)
        assertEquals(0, client.downloads)
    }

    @Test fun androidsOwnDownloadGetsNoInventedPercentageOrSecondDownload() = runTest {
        client.available = Nano.Status.DOWNLOADING
        val model = NanoController(this, prefs) { client }
        model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        assertNull((model.current as NanoState.Downloading).percent)
        model.check(download = true)
        client.available = Nano.Status.READY
        testScheduler.advanceUntilIdle()
        assertTrue(model.current is NanoState.Ready)
        assertEquals(0, client.downloads)
    }

    @Test fun closingAndReopeningKeepsTheTransferAndRechecksBeforeReportingReady() = runTest {
        val model = NanoController(this, prefs) { client }
        val first = model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        model.check(download = true)
        model.check(download = true)
        client.events.send(DownloadStatus.DownloadStarted(4_000_000_000L))
        client.events.send(DownloadStatus.DownloadProgress(1_000_000_000L))
        testScheduler.runCurrent()
        assertEquals(25, (model.current as NanoState.Downloading).percent)
        first.cancel()
        client.events.send(DownloadStatus.DownloadProgress(3_000_000_000L))
        testScheduler.runCurrent()
        assertFalse(client.closed)
        var shown: NanoState? = null
        val second = model.observe(backgroundScope) { shown = it }
        testScheduler.runCurrent()
        assertEquals(75, (shown as NanoState.Downloading).percent)
        assertEquals(1, client.downloads)
        client.available = Nano.Status.UNAVAILABLE
        client.events.send(DownloadStatus.DownloadCompleted)
        testScheduler.runCurrent()
        assertTrue(shown is NanoState.Unavailable)
        second.cancel()
        testScheduler.runCurrent()
        assertTrue(client.closed)
    }

    @Test fun aTransferFinishingWithNoDialogReleasesTheClient() = runTest {
        val model = NanoController(this, prefs) { client }
        val observer = model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        model.check(download = true)
        testScheduler.runCurrent()
        observer.cancel()
        testScheduler.runCurrent()
        assertFalse(client.closed)
        client.available = Nano.Status.READY
        client.events.send(DownloadStatus.DownloadCompleted)
        testScheduler.runCurrent()
        assertTrue(client.closed)
        assertEquals(NanoState.Ready, model.current)
    }

    @Test fun aDownloadCancelledByAndroidCanBeRetried() = runTest {
        val model = NanoController(this, prefs) { client }
        model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        model.check(download = true)
        client.events.close(CancellationException())
        testScheduler.runCurrent()
        assertTrue(model.current is NanoState.Unavailable)
        model.check()
        testScheduler.runCurrent()
        assertEquals(NanoState.Downloadable, model.current)
    }

    @Test fun unknownTotalAndFailureKeepProgressAndRetryHonest() = runTest {
        val model = NanoController(this, prefs) { client }
        model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        model.check(download = true)
        client.events.send(DownloadStatus.DownloadStarted(-1))
        client.events.send(DownloadStatus.DownloadProgress(500_000))
        testScheduler.runCurrent()
        assertNull((model.current as NanoState.Downloading).percent)
        assertTrue(model.current.description(context).contains("downloaded"))
        val full = GenAiException(Exception(), GenAiException.ErrorCode.NOT_ENOUGH_DISK_SPACE)
        client.events.send(DownloadStatus.DownloadFailed(full))
        testScheduler.runCurrent()
        assertTrue(model.current.description(context).contains("storage"))
        model.check()
        testScheduler.runCurrent()
        assertEquals(NanoState.Downloadable, model.current)
        assertEquals(1, client.downloads)
    }

    @Test fun turningOffReleasesTheClientAndPersistsWithoutCallingAICore() = runTest {
        val model = NanoController(this, prefs) { client }
        model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        model.check(download = true)
        testScheduler.runCurrent()
        model.enable(false)
        testScheduler.runCurrent()
        assertTrue(client.closed)
        assertEquals(NanoState.Off, model.current)
        val reopened = NanoController(this, prefs) { error("Unexpected AICore access") }
        reopened.observe(backgroundScope) {}
        reopened.check(download = true)
        testScheduler.runCurrent()
        assertEquals(NanoState.Off, reopened.current)
        assertNull(reopened.generate(NanoRequest(NanoTask.ROUTE, "Test")))
    }

    private fun activity(): Activity {
        WidgetCore.core = object : Core {
            override fun tokens() = sharedDesign
            override fun present(facts: String?, now: Long, seen: Long, hidden: Boolean) = error("Unexpected journal call")
        }
        return Robolectric.buildActivity(Activity::class.java).setup().get()
    }

    private fun openSettings(model: NanoController): Pair<Activity, NanoSettings> {
        val activity = activity()
        val dialog = NanoSettings(activity, model, false)
        dialog.show()
        shadowOf(Looper.getMainLooper()).idle()
        return activity to dialog
    }

    private fun Dialog.views(): Sequence<View> {
        fun children(view: View): Sequence<View> = sequence {
            yield(view)
            if (view is ViewGroup) {
                for (i in 0 until view.childCount) yieldAll(children(view.getChildAt(i)))
            }
        }
        return children(window!!.decorView)
    }

    @Test fun readySettingsContainNoTestControlsAndDoNotGenerateRequests() = runTest {
        client.available = Nano.Status.READY
        val model = NanoController(this, prefs) { client }
        val (_, dialog) = openSettings(model)
        testScheduler.runCurrent()
        val looper = shadowOf(Looper.getMainLooper())
        looper.idle()
        val texts = dialog.views().filterIsInstance<TextView>().filter { it.isShown }
        assertTrue(texts.any { it.text == "Ready on this phone" })
        assertFalse(texts.any { "Test" in it.text || "ML Kit" in it.text })
        texts.single { it.text == "Use Gemini Nano in Bubsie" }.performClick()
        looper.idle()
        assertTrue(texts.any { it.text == "Gemini Nano is off for Bubsie." })
        assertTrue(client.closed)
        dialog.dismiss()
        looper.idle()
    }

    private val snapshot get() = JSONObject("""{"scope":"account-server-child","family":"one","baby":"Robin",
        "otherNames":["Morgan"],"night":false,"sleepActive":false,
        "sleep":"idle","pump":"idle","diaper":"idle","feed":"idle"}""")

    private fun openAsk(model: NanoController, night: Boolean = false): AskDialog {
        val activity = activity()
        val app = activity.application as VoiceApplication
        app.update(snapshot.put("night", night), on = true)
        val dialog = AskDialog(activity, app, app.selection!!, model, { error("Not expected") }) {}
        dialog.show()
        shadowOf(Looper.getMainLooper()).idle()
        return dialog
    }

    private fun Dialog.visible() = views().filterIsInstance<TextView>().filter { it.isShown }
    private fun Dialog.tap(name: String) {
        visible().single { it.text == name }.performClick()
        shadowOf(Looper.getMainLooper()).idle()
    }

    @Test fun askAndReviewExposeOnlyActionsForTheCurrentTaskAndCancelDiscards() = runTest {
        client.available = Nano.Status.READY
        val dialog = openAsk(NanoController(this, prefs) { client })
        testScheduler.runCurrent()
        val looper = shadowOf(Looper.getMainLooper())
        looper.idle()
        val visible = dialog.visible()
        assertTrue(visible.any { it.text == "For Robin" })
        assertFalse(visible.any { "Test" in it.text || "Gemini" in it.text || "Speak replies" in it.text })
        dialog.tap("Quick answers")
        assertFalse(visible.any { it is EditText })
        assertTrue(visible.any { it.text == "Last dirty diaper" })
        dialog.tap("Back")
        val input = visible.filterIsInstance<EditText>().single()
        val calls = mutableListOf<NanoTask>()
        client.predict = {
            calls.add(it.task)
            when (it.task) {
                NanoTask.ROUTE -> Route("log")
                NanoTask.LOG -> Entry("bottle", "missing")
                NanoTask.DETAIL -> Detail("90 ml")
                else -> error("Unexpected model call")
            }
        }
        input.setText("Log a bottle for Morgan")
        dialog.tap("Ask")
        assertTrue(calls.isEmpty())
        input.setText("Log a bottle")
        dialog.tap("Ask")
        assertTrue(visible.any { "Include ml or oz" in it.text })
        assertFalse(visible.any { it.text == "Save" })
        input.setText("90 ml")
        dialog.tap("Ask")
        assertEquals(listOf(NanoTask.ROUTE, NanoTask.LOG, NanoTask.DETAIL), calls)
        assertTrue(visible.any { it.text == "Log a 90 ml bottle for Robin now?" })
        assertEquals(setOf("Cancel", "Save"), visible.filter { it.isClickable }.map { it.text.toString() }.toSet())
        dialog.tap("Cancel")
        assertTrue(input.isShown && input.text.isEmpty())
        assertFalse(visible.any { "90 ml" in it.text || it.text == "Save" })
        dialog.dismiss()
        looper.idle()
    }

    @Test @Config(sdk = [36])
    fun quickAnswersWorkWithoutNanoAndConnectedAppsStayOptIn() = runTest {
        val model = NanoController(this, prefs) { client }
        model.enable(false)
        val dialog = openAsk(model)
        val visible = dialog.visible()
        assertFalse(visible.any { it is EditText || it.text == "Speak" })
        dialog.tap("Quick answers")
        assertTrue(visible.any { it.text == "Last dirty diaper" })
        assertFalse(visible.any { it.text == "Log a wet diaper" })
        dialog.tap("Back")
        dialog.tap("Settings")
        val permission = visible.single { it.text == "Allow connected apps" } as android.widget.CheckBox
        assertFalse(permission.isChecked)
        assertTrue(visible.any { "lock this phone" in it.text && "Robin" in it.text })
        assertEquals(0, client.checks)
        dialog.dismiss()
        shadowOf(Looper.getMainLooper()).idle()
    }

    @Test fun onDeviceSpeechRequiresATapAndCanceledResultsCannotReachTheModel() = runTest {
        client.available = Nano.Status.READY
        ShadowSpeechRecognizer.setIsOnDeviceRecognitionAvailable(true)
        val dialog = openAsk(NanoController(this, prefs) { client })
        shadowOf(dialog.host.application).grantPermissions(android.Manifest.permission.RECORD_AUDIO)
        val looper = shadowOf(Looper.getMainLooper())
        testScheduler.runCurrent()
        looper.idle()
        assertNull(ShadowSpeechRecognizer.getLatestSpeechRecognizer())
        assertFalse(dialog.visible().any { it.text == "Ask" })
        var calls = 0
        client.predict = {
            calls++
            assertEquals("Log a 90 ml bottle", it.input)
            if (it.task == NanoTask.ROUTE) Route("log") else Entry("bottle", "90 ml")
        }
        val transcript = Bundle().apply {
            putStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION, arrayListOf("Log a 90 ml bottle"))
        }
        dialog.tap("Speak")
        val first = shadowOf(ShadowSpeechRecognizer.getLatestSpeechRecognizer())
        assertTrue(first.lastRecognizerIntent.getBooleanExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, false))
        assertTrue(dialog.visible().any { it.text == "Stop" })
        dialog.tap("Cancel")
        assertTrue(first.isDestroyed)
        first.triggerOnResults(transcript)
        looper.idle()
        assertEquals(0, calls)
        dialog.tap("Speak")
        val second = shadowOf(ShadowSpeechRecognizer.getLatestSpeechRecognizer())
        dialog.tap("Stop")
        second.triggerOnResults(transcript)
        looper.idle()
        assertEquals(2, calls)
        assertTrue(second.isDestroyed)
        assertTrue(dialog.visible().any { it.text == "Save" })
        dialog.tap("Cancel")
        dialog.dismiss()
        looper.idle()
    }

    @Test fun turningVoiceOffDropsABackgroundDownloadAndKeepsTheNanoChoice() = runTest {
        val model = NanoController(this, prefs) { client }
        val observer = model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        model.check(download = true)
        testScheduler.runCurrent()
        observer.cancel()
        testScheduler.runCurrent()
        assertFalse(client.closed)
        assertTrue(model.current is NanoState.Downloading)
        model.stop()
        testScheduler.runCurrent()
        assertTrue(client.closed)
        assertEquals(NanoState.Checking, model.current)
        assertNull(model.generate(NanoRequest(NanoTask.ROUTE, "Test")))
        client.available = Nano.Status.READY
        model.observe(backgroundScope) {}
        testScheduler.runCurrent()
        assertEquals(NanoState.Ready, model.current)
    }

    @Test @Config(sdk = [36])
    fun turningVoiceOffClosesAskBubsieAndLeavesConnectedAppsNothingToRead() = runTest {
        client.available = Nano.Status.READY
        val dialog = openAsk(NanoController(this, prefs) { client })
        testScheduler.runCurrent()
        shadowOf(Looper.getMainLooper()).idle()
        val app = RuntimeEnvironment.getApplication() as VoiceApplication
        val target = app.selection!!
        app.update(null, on = false)
        dialog.updated(app.selection)
        shadowOf(Looper.getMainLooper()).idle()
        assertFalse(dialog.isShowing)
        assertNull(app.selection)
        assertFalse(app.permitted(target))
        assertFalse(app.setConnected(target, true))
        assertNull(app.connected(Care.parse("lastFeed", "")!!))
        assertNull(app.takeProposal())
        testScheduler.runCurrent()
        assertTrue(client.closed)
    }

    @Test fun nightModeDisablesSpeechAndClosingOrSwitchingChildrenStopsWork() = runTest {
        client.available = Nano.Status.READY
        val dialog = openAsk(NanoController(this, prefs) { client }, night = true)
        testScheduler.runCurrent()
        val looper = shadowOf(Looper.getMainLooper())
        looper.idle()
        dialog.tap("Settings")
        assertFalse(dialog.visible().single { it.text == "Speak replies" }.isEnabled)
        dialog.tap("Back")
        var cancelled = 0
        client.predict = {
            try { awaitCancellation() } finally { cancelled++ }
        }
        fun submit() {
            dialog.visible().filterIsInstance<EditText>().single().setText("When did she eat?")
            dialog.tap("Ask")
        }
        submit()
        dialog.tap("Cancel")
        assertEquals(1, cancelled)
        submit()
        dialog.updated(Selection(snapshot.put("baby", "Morgan").put("night", true)))
        looper.idle()
        assertEquals(2, cancelled)
        assertFalse(dialog.isShowing)
        assertTrue(client.closed)
    }

    @Test fun settingsShowRealByteEventsAndSendStorageManagementToAndroid() = runTest {
        val ai = "com.google.android.aicore"
        shadowOf(context.packageManager).installPackage(PackageInfo().apply {
            packageName = ai
            applicationInfo = ApplicationInfo().apply { packageName = ai }
        })
        val model = NanoController(this, prefs) { client }
        val (activity, dialog) = openSettings(model)
        val looper = shadowOf(Looper.getMainLooper())
        val views = dialog.views()
        fun click(name: String) = views.filterIsInstance<TextView>().first { it.isVisible && it.text == name }.performClick()
        testScheduler.runCurrent()
        looper.idle()
        assertFalse(views.filterIsInstance<TextView>().any { it.isVisible && it.text == "Test Gemini Nano" })
        click("Download Gemini Nano")
        client.events.send(DownloadStatus.DownloadStarted(10_000_000))
        client.events.send(DownloadStatus.DownloadProgress(4_000_000))
        testScheduler.runCurrent()
        looper.idle()
        val progress = views.filterIsInstance<ProgressBar>().single()
        assertTrue(progress.isVisible)
        assertFalse(progress.isIndeterminate)
        assertEquals(40, progress.progress)
        assertTrue(views.filterIsInstance<TextView>().any { it.text.startsWith("40%") })
        client.available = Nano.Status.READY
        client.events.send(DownloadStatus.DownloadCompleted)
        client.events.close()
        testScheduler.runCurrent()
        looper.idle()
        assertFalse(progress.isVisible)
        click("Manage AICore storage")
        val intent = shadowOf(activity).nextStartedActivity
        assertEquals(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, intent.action)
        assertEquals("package:$ai", intent.dataString)
        dialog.dismiss()
        looper.idle()
    }
}
