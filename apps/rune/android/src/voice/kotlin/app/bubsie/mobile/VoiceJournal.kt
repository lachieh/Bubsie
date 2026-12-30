package app.bubsie.mobile

import android.app.KeyguardManager
import android.content.Context
import android.os.PowerManager
import android.os.SystemClock
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import java.util.TimeZone

internal fun Context.unlocked() =
    getSystemService(PowerManager::class.java).isInteractive &&
        getSystemService(KeyguardManager::class.java).let { !it.isKeyguardLocked && !it.isDeviceLocked }

internal class Selection(snapshot: JSONObject) {
    val scope = snapshot.getString("scope")
    val family = snapshot.getString("family")
    val baby = snapshot.getString("baby")
    private val otherNames = snapshot.optJSONArray("otherNames")?.let { names ->
        List(names.length()) { names.getString(it) }.toSet()
    }.orEmpty()
    val night = snapshot.getBoolean("night")
    val sleepActive = snapshot.getBoolean("sleepActive")
    private val guards = listOf("sleep", "feed", "pump", "diaper").associateWith(snapshot::getString)

    fun same(other: Selection?) =
        other != null && scope == other.scope && family == other.family && baby == other.baby &&
            otherNames == other.otherNames

    // Names never select a child. Match whole display names locally and refuse
    // a sibling or an ambiguous match even if the model would omit the name.
    fun forNano(input: String): String? {
        fun name(value: String) = Regex(
            """(?<![\p{L}\p{M}\p{N}-])${Regex.escape(value.trim())}(?![\p{L}\p{M}\p{N}-])""",
            RegexOption.IGNORE_CASE,
        )
        if (baby.isBlank() || otherNames.any { it.isNotBlank() && name(it).containsMatchIn(input) }) return null
        return name(baby).replace(input, "the baby")
    }

    fun guard(change: Care.Write) = guards.getValue(change.group)
}

internal class Proposal(
    val target: Selection,
    val change: Care.Write,
    val connected: Boolean = false,
    private val expires: Long = SystemClock.elapsedRealtime() + 60_000,
) {
    fun valid(current: Selection?) = SystemClock.elapsedRealtime() < expires &&
        target.same(current) && target.guard(change) == current?.guard(change)
}

internal data class Answer(
    val text: String,
    val success: Boolean = false,
    val anchor: JSONObject? = null,
    val asOf: String? = null,
    val metric: Long? = null,
)

// One in-flight request. All dispatch and cancellation happen on the main looper.
// Rune checks allowed synchronously immediately before touching the journal.
internal object VoiceJournal {
    private class Request(val id: Long, val permitted: () -> Boolean) {
        val done = CompletableDeferred<String>()
    }

    @Volatile private var current: Request? = null
    private var next = 0L
    private val main = android.os.Handler(android.os.Looper.getMainLooper())

    @JvmStatic private external fun submit(id: Long, action: String, value: String, guard: String): Boolean
    @JvmStatic private external fun cancel(id: Long)

    @JvmStatic fun allowed(id: Long): Boolean =
        current?.let { it.id == id && it.done.isActive && it.permitted() } == true

    @JvmStatic fun reply(id: Long, result: String) {
        main.post { current?.takeIf { it.id == id }?.done?.complete(result) }
    }

    suspend fun read(target: Selection, question: Care.Read, allowed: () -> Boolean) =
        run(target, question.action, TimeZone.getDefault().id, target.family, allowed)

    suspend fun lookup(
        target: Selection, tool: Lookup, anchor: JSONObject?, asOf: String?, allowed: () -> Boolean,
    ) = run(target, "lookup", tool.arguments(anchor, asOf), target.family, allowed)

    suspend fun verify(target: Selection, allowed: () -> Boolean) =
        run(target, "verify", "", target.family, allowed)

    suspend fun confirm(proposal: Proposal, allowed: () -> Boolean): Answer {
        val change = proposal.change
        return run(proposal.target, change.action, change.value, proposal.target.guard(change), allowed)
    }

    private suspend fun run(
        target: Selection, action: String, value: String, guard: String, permitted: () -> Boolean,
    ): Answer {
        val denied = Answer("Unlock and check the selected baby in Bubsie.")
        if (!permitted()) return denied
        if (current != null) return Answer("Another request is running. Try again shortly.")
        val request = Request(++next, permitted)
        current = request
        return try {
            if (!submit(request.id, "${target.scope}/$action", value, guard)) return denied
            val result = withTimeoutOrNull(12_000) { request.done.await() }
                ?: return Answer(if (action == "lookup") "History took too long. Try a shorter period."
                    else "No reply yet. Check the log before trying again.")
            if (!permitted()) return denied
            if (!result.startsWith("{")) return Answer(result)
            val json = JSONObject(result)
            when {
                action == "verify" && json.optBoolean("verified") -> Answer("", true)
                action == "lookup" -> Answer(
                    json.getString("spoken"), true, json.optJSONObject("anchor"), json.getString("asOf"),
                    if (json.has("metric")) json.getLong("metric") else null,
                )
                json.has("spoken") -> Answer(json.getString("spoken"), true)
                else -> denied
            }
        } finally {
            current = null
            cancel(request.id)
        }
    }
}
