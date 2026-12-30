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
import com.google.mlkit.genai.schema.annotations.Generable
import com.google.mlkit.genai.schema.annotations.Guide
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.withTimeoutOrNull

@OptIn(ExperimentalGenAiApi::class)
@Generable("Choose one care tool. Only journal lookups may request a second tool.")
data class CareIntent(
    @param:Guide(description = "One supported action or unknown", enumValues = [
        "lastSide", "diapers", "elapsed", "overnight", "missed",
        "latest", "count", "duration", "previous", "next",
        "diaper", "breast", "bottle", "milk", "sleep", "finishSleep", "switch",
        "finishFeed", "pump", "finishPump", "unknown"
    ])
    val action: String,
    @param:Guide(description = "Lookup subject, or explicit write amount with unit, side or diaper type. Otherwise empty.")
    val value: String,
    @param:Guide(description = "Name if a child was named. Otherwise empty.")
    val child: String,
    @param:Guide(description = "Lookup time window: all, today, yesterday, Nd or Nh. Empty for other actions.")
    val period: String = "",
    @param:Guide(description = "What to do after this lookup", enumValues = ["done", "compare", "after", "and"])
    val then: String = "done",
)

internal interface NanoClient : AutoCloseable {
    val name: String?
    suspend fun status(): Nano.Status
    fun download(): Flow<DownloadStatus>
    suspend fun interpret(request: NanoRequest): Care?
}

internal fun NanoRequest.content() = generateContentRequest(TextPart(prompt())) {
    maxOutputTokens = 192
}

@OptIn(ExperimentalGenAiApi::class)
internal fun NanoRequest.typedContent() =
    generateTypedContentRequest(
        generateContentRequest = content(),
        outputClass = CareIntent::class,
        // The prompt already declares the JSON shape and actions for this turn.
        // Keep the typed constraint without adding every write to read questions.
        includeSchemaInPrompt = false,
    )

@OptIn(ExperimentalGenAiApi::class)
internal class Nano : NanoClient {
    // The default is stable FULL. FAST and preview are not required on Nano 3.
    private val client = Generation.getClient()
    private var typed = false
    override var name: String? = null
        private set

    enum class Status { READY, DOWNLOADABLE, DOWNLOADING, UNAVAILABLE }

    override suspend fun status(): Status = when (client.checkStatus()) {
        FeatureStatus.AVAILABLE -> {
            // Older stable AICore releases may support prompts without schema generation.
            typed = optional { Feature.STRUCTURED_OUTPUT in client.getAvailableFeatures() } == true
            name = optional { client.getBaseModelName() }?.takeIf { it.isNotBlank() }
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

    override suspend fun interpret(request: NanoRequest): Care? {
        if (request.input.isBlank() || request.input.length > 300) return null
        if (typed && !request.plainJson) {
            val candidate = client.generateContent(request.typedContent()).candidates.singleOrNull() ?: return null
            if (candidate.finishReason != null && candidate.finishReason != Candidate.FinishReason.STOP) return null
            return request.validate(candidate.response)
        }
        val candidate = client.generateContent(request.content()).candidates.singleOrNull() ?: return null
        if (candidate.finishReason != null && candidate.finishReason != Candidate.FinishReason.STOP) return null
        return request.validate(Care.decodeIntent(candidate.text))
    }

    override fun close() = client.close()
}
