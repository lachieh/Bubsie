package app.bubsie.mobile

import org.json.JSONObject
import java.util.TimeZone

internal data class Lookup(
    val operation: String,
    val subject: String,
    val period: String = "all",
    val then: String = "done",
) {
    companion object {
        private val operations = setOf("latest", "count", "duration", "previous", "next")
        private val subjects = setOf("soiled", "wet", "diaper", "feed", "bottle", "nursing", "sleep", "pump")
        private val span = Regex("""([1-9]\d{0,2})([dh])""")

        fun from(intent: Search): Lookup? {
            val op = intent.operation
            val period = intent.period.ifEmpty { "all" }
            val then = intent.then.ifEmpty { "done" }
            if (op !in operations || intent.subject !in subjects) return null
            if (period !in setOf("all", "today", "yesterday")) {
                val (n, unit) = span.matchEntire(period)?.destructured ?: return null
                if (n.toInt() > if (unit == "d") 31 else 168) return null
            }
            if (op == "duration" && (intent.subject != "sleep" || period == "all")) return null
            if (op in setOf("next", "previous") && (period != "all" || then != "done")) return null
            when (then) {
                "compare" -> if (op != "count" && op != "duration") return null
                "after" -> if (op != "latest" || period != "all") return null
                "and", "done" -> Unit
                else -> return null
            }
            return Lookup(op, intent.subject, period, then)
        }
    }

    fun arguments(anchor: JSONObject?, asOf: String?): String = JSONObject()
        .put("operation", operation).put("subject", subject).put("period", period)
        .put("zone", TimeZone.getDefault().id).put("anchor", anchor).put("asOf", asOf).toString()

    val label: String get() = when (subject) {
        "soiled" -> "dirty diapers"
        "wet" -> "wet diapers"
        "diaper" -> "diapers"
        "feed" -> "feeds"
        "bottle" -> "bottles"
        "pump" -> "pumping"
        else -> subject
    }

    fun permits(second: Lookup): Boolean {
        if (second.then != "done" || second.operation == "previous") return false
        return when (then) {
            "compare" -> second.operation == operation && second.subject == subject && second.period != period
            "after" -> second.operation == "next" && second.subject != subject
            "and" -> second.operation != "next" && second != copy(then = "done")
            else -> false
        }
    }
}

// Negative checks only. The vocabulary can veto a mismatched prediction but
// cannot create a tool call, choose a date, or authorize a write.
private val topics = mapOf(
    "soiled" to Regex("""\b(poo(?:p)?(?:s|ed|ing)?|poo'd|soiled|dirty|stools?|bowel movements?)\b"""),
    "wet" to Regex("""\b(wet|pee(?:d|s)?|wee(?:d|s)?)\b"""),
    "diaper" to Regex("""\b(diapers?|napp(?:y|ies))\b"""),
    "bottle" to Regex("""\b(bottles?|formula)\b"""),
    "nursing" to Regex("""\b(nurs(?:e|ing|ed)|breast(?:fed|feed|feeding)?)\b"""),
    "feed" to Regex("""\b(feeds?|feeding|fed|eat|ate|eaten)\b"""),
    "sleep" to Regex("""\b(sleep(?:s|ing)?|asleep|slept|naps?|napping|woke)\b"""),
    "pump" to Regex("""\bpump(?:s|ed|ing)?\b"""),
)
private val question = Regex("""\b(when|how many|how often|most recent|what time|which side|how much sleep|how long after)\b""")
private val earlier = Regex("""\b(previous|before that|one before|prior)\b""")
private val quantity = Regex("""\b(how many|how often|count)\b""")
private val timeSpan = Regex("""\b(\d+|one|two|three|four|five|six|seven)\s+(days?|hours?)\b""")
private val eventTime = Regex("""\b(when|most recent|what time|latest)\b""")
private val fullHistory = Regex("""\b(full|all|entire|whole)\s+(?:the\s+)?(logs?|history|records?)\b""")
private val conflictingChange = Regex("""\b(no|not|never|don['’]?t|cancel|ago|last night|tomorrow|earlier|instead|or)\b""")
private val catchUp = Regex("""\b(miss(ed)?|catch me up)\b""")

internal fun Lookup.canStart(input: String): Boolean {
    val text = input.lowercase()
    if (operation == "next") return false
    if ("after" in text) {
        if (then != "after") return false
        val after = text.substringAfter("after")
        val firstTopic = topics.values.mapNotNull { it.find(after)?.range?.first }.minOrNull()
        if (firstTopic != null && topics[subject]?.find(after)?.range?.first != firstTopic) return false
    }
    if ("yesterday" in text && "today" in text && then !in setOf("compare", "and")) return false
    if (eventTime.containsMatchIn(text) && "after" !in text && " and " !in text && then != "done") return false
    return true
}

internal fun readOnlyQuestion(input: String): Boolean {
    val text = input.lowercase()
    return question.containsMatchIn(text) || earlier.containsMatchIn(text) ||
        "yesterday" in text || fullHistory.containsMatchIn(text)
}

internal fun consistentWith(input: String, request: Care): Boolean {
    val text = input.lowercase()
    if (catchUp.containsMatchIn(text) && request.action != "missed") return false
    val mentioned = topics.filterValues { it.containsMatchIn(text) }.keys.toMutableSet()
    if ("soiled" in mentioned || "wet" in mentioned) mentioned.remove("diaper")
    if ("bottle" in mentioned || "nursing" in mentioned) mentioned.remove("feed")
    if (request !is Care.Read) {
        if (readOnlyQuestion(text) || conflictingChange.containsMatchIn(text)) return false
        val allowed = when (request.action) {
            "diaper" -> setOf("diaper", "soiled", "wet")
            "bottle" -> setOf("bottle", "feed")
            "milk", "pump", "finishPump" -> setOf("pump")
            "breast", "finishFeed", "switch" -> setOf("nursing", "feed")
            "sleep", "finishSleep" -> setOf("sleep")
            else -> return false
        }
        if (!allowed.containsAll(mentioned)) return false
        if (request is Care.Write && request.action == "diaper") {
            if ("wet" in mentioned && request.value == "soiled") return false
            if ("soiled" in mentioned && request.value == "wet") return false
        }
        return true
    }
    val lookup = request.lookup
    if (lookup == null) {
        if ("soiled" in mentioned || "wet" in mentioned || earlier.containsMatchIn(text) ||
            timeSpan.containsMatchIn(text) || "yesterday" in text || "after" in text) return false
        return when (request.action) {
            "lastFeed" -> "feed" in mentioned && mentioned.size == 1
            "lastSide" -> "side" in text || "nursing" in mentioned
            "diapers" -> "diaper" in mentioned && !eventTime.containsMatchIn(text) && "last" !in text
            else -> mentioned.isEmpty() || (!eventTime.containsMatchIn(text) && !quantity.containsMatchIn(text))
        }
    }
    if (mentioned.isNotEmpty() && lookup.subject !in mentioned) return false
    if (quantity.containsMatchIn(text) && lookup.operation != "count" &&
        !(lookup.operation == "duration" && ("hour" in text || "minute" in text))) return false
    if (eventTime.containsMatchIn(text) && lookup.operation in setOf("count", "duration")) return false
    if (earlier.containsMatchIn(text) && lookup.operation != "previous") return false
    if (!earlier.containsMatchIn(text) && lookup.operation == "previous") return false
    val days = setOf("today", "yesterday").filter { it in text }
    if (days.isNotEmpty() && lookup.period !in days) return false
    if (days.size == 2 && lookup.subject == "sleep" && !quantity.containsMatchIn(text) &&
        lookup.operation != "duration") return false
    val span = timeSpan.find(text)
    // A model-supplied "today" can hide the most recent event. Require
    // evidence of a time window before narrowing a latest-event search.
    if (days.isEmpty() && lookup.period != "all" &&
        (fullHistory.containsMatchIn(text) || (lookup.operation == "latest" && span == null))) return false
    span?.destructured?.let { (n, unit) ->
        val number = n.toIntOrNull() ?: listOf("", "one", "two", "three", "four", "five", "six", "seven").indexOf(n)
        if (lookup.period != "$number${unit.first()}") return false
    }
    return true
}
