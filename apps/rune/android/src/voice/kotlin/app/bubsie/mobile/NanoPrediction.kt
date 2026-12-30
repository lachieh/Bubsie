@file:OptIn(com.google.mlkit.genai.common.ExperimentalGenAiApi::class)

package app.bubsie.mobile

import android.util.JsonReader
import android.util.JsonToken
import com.google.mlkit.genai.schema.annotations.Generable
import com.google.mlkit.genai.schema.annotations.Guide
import java.io.IOException
import java.io.StringReader
import kotlin.reflect.KClass

// A model can decline a request concerning another child. It can never supply
// a name or select an account, server, child, record or timer.
sealed interface Prediction

@Generable("Request category")
data class Route(
    @param:Guide(enumValues = ["lookup", "summary", "log", "timer", "otherChild", "unknown"])
    val kind: String,
) : Prediction

@Generable("Journal lookup")
data class Search(
    @param:Guide(enumValues = ["latest", "previous", "count", "duration", "next", "unknown"])
    val operation: String,
    @param:Guide(enumValues = ["soiled", "wet", "diaper", "feed", "bottle", "nursing", "sleep", "pump"])
    val subject: String,
    val period: String,
    @param:Guide(enumValues = ["done", "compare", "after", "and"])
    val then: String,
) : Prediction

@Generable("Care summary")
data class Summary(
    @param:Guide(enumValues = ["lastSide", "diapers", "elapsed", "overnight", "missed", "unknown"])
    val summary: String,
) : Prediction

@Generable("Proposed journal entry")
data class Entry(
    @param:Guide(enumValues = ["diaper", "bottle", "milk", "unknown"])
    val type: String,
    val value: String,
) : Prediction

@Generable("Timer change")
data class TimerChange(
    @param:Guide(enumValues = ["sleep", "finishSleep", "nurseLeft", "nurseRight", "nurse",
        "switch", "finishFeed", "pump", "finishPump", "unknown"])
    val command: String,
) : Prediction

@Generable("Answer to one missing detail")
data class Detail(val value: String) : Prediction

internal enum class NanoTask(val output: KClass<out Prediction>) {
    ROUTE(Route::class), LOOKUP(Search::class), SUMMARY(Summary::class),
    LOG(Entry::class), TIMER(TimerChange::class), DETAIL(Detail::class);

    // Devices without guided generation must supply the same exact set of
    // string fields. Never coerce an argument or ignore a second action.
    fun decode(output: String): Prediction? {
        if (output.length !in 1..512) return null
        val text = output.trim()
        val json = if (text.startsWith("```json") && text.endsWith("```"))
            text.removeSurrounding("```json", "```").trim() else text
        val fields = mutableMapOf<String, String>()
        try {
            JsonReader(StringReader(json)).use { reader ->
                reader.beginObject()
                while (reader.hasNext()) {
                    val name = reader.nextName()
                    if (name in fields || reader.peek() != JsonToken.STRING) return null
                    fields[name] = reader.nextString()
                }
                reader.endObject()
                if (reader.peek() != JsonToken.END_DOCUMENT) return null
            }
        } catch (_: IOException) {
            return null
        } catch (_: IllegalStateException) {
            return null
        }
        val result = when (this) {
            ROUTE -> Route(fields.remove("kind") ?: return null)
            LOOKUP -> Search(fields.remove("operation") ?: return null, fields.remove("subject") ?: return null,
                fields.remove("period") ?: return null, fields.remove("then") ?: return null)
            SUMMARY -> Summary(fields.remove("summary") ?: return null)
            LOG -> Entry(fields.remove("type") ?: return null, fields.remove("value") ?: return null)
            TIMER -> TimerChange(fields.remove("command") ?: return null)
            DETAIL -> Detail(fields.remove("value") ?: return null)
        }
        return result.takeIf { fields.isEmpty() }
    }
}
