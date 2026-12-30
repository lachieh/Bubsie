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
        generate: suspend (NanoRequest) -> Prediction?,
    ): Care? {
        if (input.isBlank() || input.length > 300) return null
        if (followUp != null) {
            if (readOnly) return null
            val detail = when (followUp.action) {
                "diaper" -> "Diaper type only. Use wet, soiled (poo), or both."
                "breast" -> "Nursing side only. Use left or right."
                "bottle", "milk" -> "Volume only. Use digits plus ml or oz. Never convert or supply a missing unit."
                else -> return null
            }
            val reply = generate(NanoRequest(NanoTask.DETAIL, input, detail, readOnly = false)) as? Detail
                ?: return null
            if (reply.value == "otherChild") throw UnverifiedChild()
            val change = Care.parse(followUp.action, reply.value, input) as? Care.Write
            return change?.takeIf { consistentWith(input, it) }
        }
        val prior = previous?.let {
            "Previous result subject: $it. For 'before that' choose previous, subject $it, period all."
        }.orEmpty()
        val routeRequest = NanoRequest(NanoTask.ROUTE, input, readOnly = readOnly)
        var repair = false
        val route = try {
            generate(routeRequest)
        } catch (e: GenAiException) {
            if (!e.canRetryAsJson()) throw e
            repair = true
            generate(NanoRequest(NanoTask.ROUTE, input, plainJson = true))
        }
        val task = when ((route as? Route)?.kind) {
            "otherChild" -> throw UnverifiedChild()
            "lookup" -> NanoTask.LOOKUP
            "summary" -> NanoTask.SUMMARY
            "log" -> if (readOnly || repair) return null else NanoTask.LOG
            "timer" -> if (readOnly || repair) return null else NanoTask.TIMER
            else -> return null
        }
        val reading = task == NanoTask.LOOKUP || task == NanoTask.SUMMARY
        val context = if (task == NanoTask.LOOKUP) prior else ""
        suspend fun extract(json: Boolean) =
            generate(NanoRequest(task, input, context, readOnly = reading, plainJson = json))

        if (!reading || repair) return validate(input, task, extract(repair))
        // Repair only a malformed or inconsistent read. An explicit abstention,
        // another child, a policy block or a cancelled call ends the turn.
        val first = try {
            extract(false)
        } catch (e: GenAiException) {
            if (!e.canRetryAsJson()) throw e
            null
        }
        if (first is Search && first.operation == "unknown" || first is Summary && first.summary == "unknown") {
            return null
        }
        return validate(input, task, first) ?: validate(input, task, extract(true))
    }

    private fun validate(input: String, task: NanoTask, answer: Prediction?): Care? {
        val result = when (task) {
            NanoTask.LOOKUP -> {
                val tool = lookup(input, answer) ?: return null
                if (!tool.canStart(input) || (tool.operation == "previous" && tool.subject != previous)) return null
                return Care.Read("lookup", tool)
            }
            NanoTask.SUMMARY -> {
                val action = (answer as? Summary)?.summary ?: return null
                if (action !in setOf("lastSide", "diapers", "elapsed", "overnight", "missed")) return null
                Care.parse(action, "") as? Care.Read
            }
            NanoTask.LOG -> {
                val entry = answer as? Entry ?: return null
                if (entry.type !in setOf("diaper", "bottle", "milk")) return null
                Care.parse(entry.type, entry.value.takeUnless { it == "missing" }.orEmpty(), input)
            }
            NanoTask.TIMER -> when (val command = (answer as? TimerChange)?.command) {
                "nurseLeft" -> Care.parse("breast", "left")
                "nurseRight" -> Care.parse("breast", "right")
                "nurse" -> Care.parse("breast", "")
                "sleep", "finishSleep", "finishFeed", "switch", "pump", "finishPump" -> Care.parse(command, "")
                else -> null
            }
            else -> null
        }
        return result?.takeIf { consistentWith(input, it) }
    }

    fun lookup(input: String, answer: Prediction?): Lookup? {
        val tool = Lookup.from(answer as? Search ?: return null) ?: return null
        return tool.takeIf { consistentWith(input, Care.Read("lookup", it)) }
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
            "compare" -> "Use operation ${first.operation}, subject ${first.subject}, for the OTHER period in the question."
            "after" -> "Use operation next, subject the OTHER event that follows ${first.subject}, period all."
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
