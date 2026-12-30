package app.bubsie.mobile

import com.google.mlkit.genai.common.DownloadStatus
import com.google.mlkit.genai.common.ExperimentalGenAiApi
import com.google.mlkit.genai.common.FeatureStatus
import com.google.mlkit.genai.prompt.Candidate
import com.google.mlkit.genai.prompt.Feature
import com.google.mlkit.genai.prompt.Generation
import com.google.mlkit.genai.prompt.TextPart
import com.google.mlkit.genai.prompt.generateContentRequest
import com.google.mlkit.genai.prompt.generateTypedContentRequest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.withTimeoutOrNull

internal interface NanoClient : AutoCloseable {
    suspend fun status(): Nano.Status
    fun download(): Flow<DownloadStatus>
    suspend fun generate(request: NanoRequest): Prediction?
}

internal fun NanoRequest.content() = generateContentRequest(TextPart(prompt())) {
    maxOutputTokens = 96
}

@OptIn(ExperimentalGenAiApi::class)
internal fun NanoRequest.typedContent() =
    generateTypedContentRequest(
        generateContentRequest = content(),
        outputClass = task.output,
        // The prompt already declares the JSON shape and actions for this turn.
        // Keep the typed constraint without adding every write to read questions.
        includeSchemaInPrompt = false,
    )

@OptIn(ExperimentalGenAiApi::class)
internal class Nano : NanoClient {
    // The default is stable FULL. FAST and preview are not required on Nano 3.
    private val client = Generation.getClient()
    private var typed = false

    enum class Status { READY, DOWNLOADABLE, DOWNLOADING, UNAVAILABLE }

    override suspend fun status(): Status = when (client.checkStatus()) {
        FeatureStatus.AVAILABLE -> {
            // Older stable AICore releases may support prompts without schema generation.
            typed = optional { Feature.STRUCTURED_OUTPUT in client.getAvailableFeatures() } == true
            Status.READY
        }
        FeatureStatus.DOWNLOADABLE -> Status.DOWNLOADABLE
        FeatureStatus.DOWNLOADING -> Status.DOWNLOADING
        else -> Status.UNAVAILABLE
    }

    private suspend fun <T> optional(block: suspend () -> T) = try {
        withTimeoutOrNull(2_000) { block() }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }

    override fun download() = client.download()

    override suspend fun generate(request: NanoRequest): Prediction? {
        if (request.input.isBlank() || request.input.length > 300) return null
        if (typed && !request.plainJson) {
            val candidate = client.generateContent(request.typedContent()).candidates.singleOrNull() ?: return null
            if (candidate.finishReason != null && candidate.finishReason != Candidate.FinishReason.STOP) return null
            return candidate.response
        }
        val candidate = client.generateContent(request.content()).candidates.singleOrNull() ?: return null
        if (candidate.finishReason != null && candidate.finishReason != Candidate.FinishReason.STOP) return null
        return request.decode(candidate.text)
    }

    override fun close() = client.close()
}
