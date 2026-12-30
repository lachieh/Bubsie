package app.bubsie.mobile

import android.app.Activity
import android.content.Context
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInfo
import android.os.Looper
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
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
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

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
        var generate: suspend (NanoRequest) -> Care? = { error("Unexpected inference") }
        val events = Channel<DownloadStatus>(Channel.UNLIMITED)
        override val name = "nano-v3"
        override suspend fun status(): Nano.Status {
            checks++
            return available
        }
        override fun download() = events.receiveAsFlow().also { downloads++ }
        override suspend fun interpret(request: NanoRequest) = generate(request)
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
        assertEquals(NanoState.Ready("nano-v3"), model.current)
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
        assertEquals(NanoState.Ready("nano-v3"), model.current)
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
        assertNull(reopened.interpret(NanoRequest("Test")))
    }

    private fun openSettings(model: NanoController): Pair<Activity, NanoSettings> {
        WidgetCore.core = object : Core {
            override fun tokens(): String {
                val palette = """{"surface":0,"surface-raised":0,"neutral-800":0,"neutral-600":0,"neutral-200":0,"primary-500":0}"""
                return """{"light":$palette,"dark":$palette,"shapes":[],"icons":{}}"""
            }
            override fun present(facts: String?, now: Long, seen: Long, hidden: Boolean) = error("Unexpected journal call")
        }
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val dialog = NanoSettings(activity, model, false)
        dialog.show()
        shadowOf(Looper.getMainLooper()).idle()
        return activity to dialog
    }

    private fun NanoSettings.views(): Sequence<View> {
        fun children(view: View): Sequence<View> = sequence {
            yield(view)
            if (view is ViewGroup) {
                for (i in 0 until view.childCount) yieldAll(children(view.getChildAt(i)))
            }
        }
        return children(window!!.decorView)
    }

    @Test fun settingsProbeRequiresTheCorrectPredictionAndStopsWhenDisabled() = runTest {
        client.available = Nano.Status.READY
        val model = NanoController(this, prefs) { client }
        val (_, dialog) = openSettings(model)
        val looper = shadowOf(Looper.getMainLooper())
        testScheduler.runCurrent()
        looper.idle()
        val views = dialog.views().filterIsInstance<TextView>().filter { it.isVisible }
        val test = views.first { it.text == "Test Gemini Nano" }
        fun runProbe(): List<String> {
            test.performClick()
            looper.idle()
            return views.map { it.text.toString() }.toList()
        }
        client.generate = { request ->
            assertEquals("When did the baby last poop?", request.input)
            assertTrue(request.readOnly)
            request.validate(CareIntent("latest", "soiled", ""))
        }
        assertTrue(runProbe().any { it.startsWith("Passed.") })
        client.generate = { Care.Read("lookup", Lookup("latest", "feed")) }
        assertTrue(runProbe().any { it.contains("couldn’t verify") })
        client.generate = { throw GenAiException(Exception("private detail"), GenAiException.ErrorCode.BUSY) }
        val busy = runProbe()
        assertTrue(busy.any { it.contains("ML Kit 9") })
        assertFalse(busy.any { it.contains("private detail") })
        var cancelled = false
        client.generate = { try { awaitCancellation() } finally { cancelled = true } }
        runProbe()
        assertFalse(test.isEnabled)
        model.enable(false)
        looper.idle()
        assertTrue(cancelled)
        assertFalse(test.isVisible)
        dialog.dismiss()
        looper.idle()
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
