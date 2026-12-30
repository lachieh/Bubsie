package app.bubsie.mobile

import android.os.SystemClock
import com.google.mlkit.genai.common.GenAiException
import org.json.JSONObject
import kotlin.math.abs

// One Ask dialog, one verified selection. Keep only the last event reference
// for a short follow-up. The reference and the spoken answer never enter Nano.
internal class HistorySession(private val clock: () -> Long = SystemClock::elapsedRealtime) {
    private var reference: JSONObject? = null
    private var expires = 0L

    fun clear() { reference = null }
    val previous get() = reference?.takeIf { clock() < expires }?.getString("subject")

    suspend fun interpret(
        input: String,
        followUp: Care.Missing?,
        readOnly: Boolean = readOnlyQuestion(input),
        generate: suspend (NanoRequest) -> Care?,
    ): Care? {
        if (followUp != null) return generate(NanoRequest(input, followUp, readOnly = readOnly))
        val prior = previous?.let {
            "The previous result was a $it. For 'before that' use action previous, value $it, period all."
        }.orEmpty()
        var failure: GenAiException? = null
        val first = try {
            generate(NanoRequest(input, context = prior, readOnly = readOnly))?.withHistory()
        } catch (e: GenAiException) {
            if (!e.canRetryAsJson()) throw e
            failure = e
            null
        }
        if (first != null && validStart(input, first)) return first
        // A failed prediction can only be retried as a read. Never repair into a write.
        val retry = generate(NanoRequest(
            input,
            context = "$prior READ only. Match subject and period. When means latest, how many means count.",
            readOnly = true,
            plainJson = true,
        ))?.withHistory() as? Care.Read
        if (retry != null && validStart(input, retry)) return retry
        if (failure != null) throw failure
        return null
    }

    // Older model output may still use the summary tool for a feed.
    // The narrower AppFunctions API deliberately keeps its original contract.
    private fun Care.withHistory(): Care =
        if (this is Care.Read && action == "lastFeed") Care.Read("lookup", Lookup("latest", "feed")) else this

    private fun validStart(input: String, read: Care): Boolean {
        if (read !is Care.Read) return true
        val tool = read.lookup ?: return true
        return tool.canStart(input) && (tool.operation != "previous" || tool.subject == previous)
    }

    // The executor only accepts read tools. At most two lookups, with at most
    // one model continuation. Neither generated prose nor arbitrary IDs are used.
    suspend fun run(
        first: Lookup,
        read: suspend (Lookup, JSONObject?, String?) -> Answer,
        next: suspend (String) -> Lookup?,
    ): Answer {
        val anchor = if (first.operation == "previous" && first.subject == previous) reference else null
        clear()
        if (first.operation == "previous" && anchor == null) return Answer("Ask for the latest entry first.")
        val a = read(first, anchor, null)
        if (!a.success) return a
        if (first.then == "done") return remember(a)
        if (first.then == "after" && a.anchor == null) return a
        val request = when (first.then) {
            "compare" -> "Use action ${first.operation}, value ${first.subject}, for the OTHER period in the question."
            "after" -> "Use action next, value the OTHER event that follows ${first.subject}, period all."
            else -> "Choose the other lookup from the question."
        }
        val fact = a.metric?.let { if (first.operation == "duration") "$it seconds" else "$it events" }
            ?: if (a.anchor != null) "found" else "empty"
        val second = next("""
            First lookup completed: ${first.operation} ${first.subject} ${first.period} returned $fact.
            $request Return only the SECOND lookup with then=done. No writes.
        """.trimIndent())?.takeIf(first::permits)
            ?: return Answer("I couldn’t verify both lookups. Try asking each question separately.")
        val b = read(second, if (first.then == "after") a.anchor else null, a.asOf)
        if (!b.success) return b
        if (first.then == "compare" ||
            (first.then == "and" && first.subject == second.subject && first.operation == second.operation &&
                first.period != second.period && a.metric != null && b.metric != null)) {
            if (a.metric == null || b.metric == null) return Answer("I couldn’t compare those periods.")
            val difference = a.metric - b.metric
            val amount = if (first.operation == "duration") duration(abs(difference)) else abs(difference).toString()
            val period = when (first.period) {
                "today" -> "Today"
                "yesterday" -> "Yesterday"
                else -> "The first period"
            }
            val direction = when {
                difference == 0L -> "Both periods were equal."
                difference > 0L -> "$period had $amount more."
                else -> "$period had $amount less."
            }
            return Answer("${a.text} ${b.text} $direction", true)
        }
        return remember(b.copy(text = "${a.text} ${b.text}"))
    }

    private fun remember(answer: Answer): Answer {
        reference = answer.anchor
        expires = clock() + 120_000
        return answer
    }

    private fun duration(seconds: Long): String = listOf(
        seconds / 3600 to "hour", seconds / 60 % 60 to "minute", seconds % 60 to "second"
    ).filter { it.first > 0 }.joinToString(" and ") { (n, unit) -> if (n == 1L) "1 $unit" else "$n ${unit}s" }
}
