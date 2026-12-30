package app.bubsie.mobile

import android.content.SharedPreferences
import androidx.core.content.edit
import com.google.mlkit.genai.common.DownloadStatus
import com.google.mlkit.genai.common.GenAiException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

internal sealed class NanoState {
    data object Off : NanoState()
    data object Checking : NanoState()
    data object Downloadable : NanoState()
    data object Ready : NanoState()
    data class Unavailable(val message: String) : NanoState()
    data class Downloading(val bytes: Long = 0, val total: Long? = null) : NanoState() {
        val percent: Int? get() = total?.takeIf { it > 0 }?.let {
            (100.0 * bytes / it).toInt().coerceIn(0, 100)
        }
    }
}

// Main thread. Only an explicit download outlives the last visible dialog.
// AICore owns the assets, including downloads started by another app.
internal class NanoController(
    private val scope: CoroutineScope,
    private val prefs: SharedPreferences,
    private val create: () -> NanoClient = ::Nano,
) {
    private val state = MutableStateFlow<NanoState>(
        if (prefs.getBoolean("useNano", true)) NanoState.Checking else NanoState.Off
    )
    private var client: NanoClient? = null
    private var worker: Job? = null
    private var downloading = false
    private var observers = 0
    val current get() = state.value

    fun observe(owner: CoroutineScope, render: (NanoState) -> Unit) = owner.launch {
        observers++
        try {
            if (observers == 1) check()
            state.collect(render)
        } finally {
            observers--
            if (observers == 0 && !downloading) release()
        }
    }

    fun enable(use: Boolean) {
        if (use == (current != NanoState.Off)) return
        prefs.edit { putBoolean("useNano", use) }
        if (use) {
            state.value = NanoState.Checking
            check()
        } else {
            state.value = NanoState.Off
            release()
        }
    }

    // Keeps the caregiver's own Nano choice for when voice comes back.
    fun stop() {
        release()
        if (current != NanoState.Off) state.value = NanoState.Checking
    }

    private fun release() {
        worker?.cancel()
        worker = null
        downloading = false
        client?.close()
        client = null
    }

    suspend fun generate(request: NanoRequest): Prediction? {
        currentCoroutineContext().ensureActive()
        if (current !is NanoState.Ready) return null
        val active = client ?: return null
        val result = active.generate(request)
        currentCoroutineContext().ensureActive()
        return result.takeIf { active === client && current is NanoState.Ready }
    }

    fun check(download: Boolean = false) {
        if (current == NanoState.Off || worker?.isActive == true) return
        if (download && current != NanoState.Downloadable) return
        state.value = NanoState.Checking
        downloading = download
        worker = scope.launch {
            try {
                val model = client ?: create().also { client = it }
                // Another app might have installed the model since we drew the button.
                var status = availability(model)
                if (download && status == Nano.Status.DOWNLOADABLE) {
                    transfer(model)
                    status = availability(model)
                }
                downloading = false
                while (status == Nano.Status.DOWNLOADING && observers > 0) {
                    // Android does not provide byte counts for an external download.
                    state.value = NanoState.Downloading()
                    delay(3_000)
                    status = availability(model)
                }
                state.value = when (status) {
                    Nano.Status.READY -> NanoState.Ready
                    Nano.Status.DOWNLOADABLE -> NanoState.Downloadable
                    Nano.Status.DOWNLOADING -> NanoState.Downloading()
                    Nano.Status.UNAVAILABLE -> NanoState.Unavailable(
                        "Gemini Nano isn’t available. Check Android and AICore updates."
                    )
                }
            } catch (e: Exception) {
                // AICore can cancel a transfer itself. Propagate our own cancellation.
                currentCoroutineContext().ensureActive()
                val message = (e as? GenAiException)?.guidance()
                    ?: if (download) "Download interrupted. Check your connection and storage."
                    else "Couldn’t reach AICore. Check for system updates."
                state.value = NanoState.Unavailable(message)
            } finally {
                if (isActive) {
                    worker = null
                    downloading = false
                    if (observers == 0) release()
                }
            }
        }
    }

    private suspend fun availability(model: NanoClient): Nano.Status {
        val status = withTimeoutOrNull(15_000) { model.status() } ?: error("AICore timed out")
        currentCoroutineContext().ensureActive()
        return status
    }

    private suspend fun transfer(model: NanoClient) {
        var total: Long? = null
        state.value = NanoState.Downloading()
        model.download().first { update ->
            currentCoroutineContext().ensureActive()
            when (update) {
                is DownloadStatus.DownloadStarted -> {
                    total = update.bytesToDownload.takeIf { it > 0 }
                    state.value = NanoState.Downloading(total = total)
                }
                is DownloadStatus.DownloadProgress ->
                    state.value = NanoState.Downloading(update.totalBytesDownloaded.coerceAtLeast(0), total)
                is DownloadStatus.DownloadFailed -> throw update.e
                DownloadStatus.DownloadCompleted -> return@first true
            }
            false
        }
        state.value = NanoState.Checking
    }
}
