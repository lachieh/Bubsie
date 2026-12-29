package app.bubsie.mobile

internal class Timer(val id: String, val started: Long, val pausedSeconds: Long?, val finish: String)

/** One log button as the app last saved it. Commands are opaque here. */
internal class Action(
    val kind: String, val name: String, val variant: String, val running: String, val instant: Boolean,
    val last: String?, val start: String?, val finish: String?, val undo: String?, val timer: Timer?,
)

internal sealed interface Face {
    data object Ready : Face
    /** [started] is null once the saved copy is too old to say the timer is still going. */
    data class Running(val id: String, val started: Long?, val finish: String) : Face
    data class Paused(val id: String, val seconds: Long, val finish: String) : Face
    data class Logged(val id: String, val undo: String) : Face
}

internal enum class Op { START, FINISH, UNDO }

/** A tap the widget has shown but the app may not have saved yet. */
internal data class Tap(
    val op: Op, val at: Long, val id: String, val command: String,
    val instant: Boolean, val undo: String?, val finish: String?, val saved: Boolean = false,
)

internal object TimerTaps {
    /** Longer than a cold start without a connection. */
    const val WAIT = 20_000L
    const val UNDO = 8_000L
    private const val DOUBLE_TAP = 1_000L
    private const val JUST_STARTED = 2_000L
    /** The app treats a new entry this soon after the last one as a repeat. */
    private const val JUST_FINISHED = 3_000L

    fun face(action: Action, tap: Tap?, now: Long, fresh: Boolean = true): Face {
        val saved = when {
            action.timer == null -> Face.Ready
            action.timer.pausedSeconds != null -> Face.Paused(action.timer.id, action.timer.pausedSeconds, action.timer.finish)
            else -> Face.Running(action.timer.id, action.timer.started.takeIf { fresh }, action.timer.finish)
        }
        if (tap == null || now - tap.at !in 0 until lifetime(tap)) return saved
        return when (tap.op) {
            Op.START -> when {
                tap.instant -> if (failed(action, tap)) saved else Face.Logged(tap.id, tap.undo!!)
                tap.saved || action.timer != null -> saved
                else -> Face.Running(tap.id, tap.at, tap.finish!!)
            }
            Op.FINISH -> if (tap.saved || action.timer != null && action.timer.id != tap.id) saved else Face.Ready
            Op.UNDO -> Face.Ready
        }
    }

    private fun lifetime(tap: Tap) = if (tap.op == Op.START && tap.instant) UNDO else WAIT

    /** Null once the tap no longer changes what is shown. */
    fun expires(tap: Tap): Long? = when {
        tap.op == Op.START && tap.instant -> tap.at + UNDO
        tap.saved -> null
        else -> tap.at + WAIT
    }

    /** The app has answered and the saved copy does not show what the tap asked for. */
    fun failed(action: Action, tap: Tap) = tap.saved && when (tap.op) {
        Op.START -> if (tap.instant) action.last != tap.id else action.timer?.id != tap.id
        Op.FINISH -> action.timer?.id == tap.id
        Op.UNDO -> action.last == tap.id
    }

    /** The tap to show and send, or null for a repeat or a button that has since changed. */
    fun next(action: Action, tap: Tap?, op: Op, id: String?, now: Long, newId: () -> String): Tap? {
        val face = face(action, tap, now)
        val since = if (tap == null || now < tap.at) Long.MAX_VALUE else now - tap.at
        fun at(command: String) = "$command?at=$now"
        return when {
            op == Op.START && face == Face.Ready -> {
                val start = action.start ?: return null
                if (tap?.op == Op.FINISH && since < JUST_FINISHED || since < DOUBLE_TAP) return null
                val new = newId()
                Tap(
                    op, now, new, "${at(start)}&id=$new", action.instant,
                    action.undo?.replace("{id}", new), action.finish?.replace("{id}", new),
                ).takeIf { if (action.instant) it.undo != null else it.finish != null }
            }
            op == Op.FINISH && face is Face.Running && face.id == id ->
                if (face.started != null && now - face.started in 0 until JUST_STARTED) null
                else Tap(op, now, id, at(face.finish), false, null, null)
            op == Op.FINISH && face is Face.Paused && face.id == id ->
                Tap(op, now, id, at(face.finish), false, null, null)
            op == Op.UNDO && face is Face.Logged && face.id == id ->
                if (since < DOUBLE_TAP) null else Tap(op, now, id, at(face.undo), true, null, null)
            else -> null
        }
    }
}
