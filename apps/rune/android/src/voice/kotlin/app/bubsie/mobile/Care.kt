package app.bubsie.mobile

import android.icu.text.MessageFormat
import java.util.Locale
import kotlin.math.roundToInt

internal sealed class Care(val action: String) {
    class Read(action: String, val lookup: Lookup? = null) : Care(action)
    class Write(action: String, val value: String, val group: String, val description: String) : Care(action)
    class Missing(action: String, val prompt: String) : Care(action)

    companion object {
        private val volume = Regex("""([0-9]{1,4}(?:\.[0-9]{1,2})?)\s*(ml|oz)""")
        private val units = Regex("""(?i)(?<![a-z])(ml|milliliters?|millilitres?|oz|ounces?)\b""")
        private val digits = Regex("""[-+]?\d+(?:[.,]\d+)?""")

        fun parse(action: String, value: String, input: String? = null): Care? {
            if (action.length > 16 || value.length > 32) return null
            fun timer(group: String, label: String) =
                if (value.isEmpty()) Write(action, "", group, label) else null
            return when (action) {
                "lastFeed", "lastSide", "diapers", "elapsed", "overnight", "missed" ->
                    if (value.isEmpty()) Read(action) else null
                "sleep" -> timer("sleep", "Start sleep")
                "finishSleep" -> timer("sleep", "Finish sleep")
                "pump" -> timer("pump", "Start pumping")
                "finishPump" -> timer("pump", "Finish pumping")
                "finishFeed" -> timer("feed", "Finish feeding")
                "switch" -> timer("feed", "Switch nursing sides")
                "breast" -> when (value) {
                    "" -> Missing(action, "Which side, left or right?")
                    "left", "right" -> Write(action, value, "feed", "Start nursing on the $value")
                    else -> null
                }
                "diaper" -> when (value) {
                    "" -> Missing(action, "Was the diaper wet, soiled or both?")
                    "wet", "soiled", "both" -> {
                        val kind = if (value == "both") "wet and soiled" else value
                        Write(action, value, "diaper", "Log a $kind diaper")
                    }
                    else -> null
                }
                "bottle", "milk" -> {
                    if (value.isEmpty()) return Missing(action, "How much? Include ml or oz.")
                    val (number, unit) = volume.matchEntire(value)?.destructured ?: return null
                    val amount = number.toDouble()
                    val ml = if (unit == "oz") (amount * 29.5735).roundToInt()
                        else number.toIntOrNull() ?: return null
                    if (ml !in 1..2000 || amount <= 0) return null
                    // Check Nano's extracted quantity against the transcript. AppFunctions
                    // supplies a typed argument directly and has no transcript.
                    if (input != null) {
                        val stated = units.findAll(input).singleOrNull()?.value?.lowercase()
                            ?: return Missing(action, "How much? Include ml or oz.")
                        val statedUnit = if (stated.startsWith("m")) "ml" else "oz"
                        if (statedUnit != unit) return null
                        val numbers = digits.findAll(input).map { it.value }.toList()
                        if (numbers.isEmpty()) {
                            val words = MessageFormat("{0,spellout}", Locale.US).format(arrayOf(amount))
                            val spoken = Regex("""\b${Regex.escape(words.replace('-', ' '))}\b""")
                            if (!spoken.containsMatchIn(input.lowercase().replace('-', ' '))) {
                                return Missing(action, "How much? Include ml or oz.")
                            }
                        } else if (numbers.singleOrNull()?.toDoubleOrNull() != amount) return null
                    }
                    val label = if (unit == "oz") "$number oz ($ml ml)" else "$ml ml"
                    if (action == "milk") Write(action, "$ml", "pump", "Log $label of pumped milk")
                    else Write(action, "$ml", "feed", "Log a $label bottle")
                }
                else -> null
            }
        }
    }
}
