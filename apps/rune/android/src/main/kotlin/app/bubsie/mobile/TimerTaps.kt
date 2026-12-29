package app.bubsie.mobile

internal class Timer(val id: String, val started: Long, val pausedSeconds: Long?, val finish: String)

internal class Action(
    val kind: String, val name: String, val variant: String, val running: String, val instant: Boolean,
    val start: String?, val undo: String?, val timer: Timer?,
)

internal sealed interface Face {
    data object Ready : Face
    data class Running(val id: String, val started: Long?, val failed: Boolean = false) : Face
    data class Paused(val id: String, val seconds: Long, val failed: Boolean = false) : Face
    data class Logged(val id: String, val variant: String) : Face
    data class Lost(val id: String, val op: Op, val at: Long) : Face
}

internal enum class Op { START, FINISH, UNDO, DISMISS }

internal data class Tap(
    val kind: String, val scope: String, val op: Op, val at: Long, val id: String, val command: String,
    val lasting: Boolean, val answer: Boolean? = null, val undo: String? = null, val variant: String? = null,
) {
    val until get() = at + TimerTaps.limit(lasting)
    val givesUp get() = until + TimerTaps.MARGIN

    fun failed(now: Long) = answer == false || answer == null && now >= givesUp
    fun waiting(now: Long) = answer == null && now < givesUp
}

internal object TimerTaps {
    private const val SOON = 18_000L
    private const val DAY = 24 * 3_600_000L
    const val MARGIN = 2_000L
    const val UNDO = 8_000L
    private const val RESEND = 20_000L
    private const val LOOK_AGAIN = 5 * 60_000L
    private const val SHOW_FAILURE = DAY / 2
    private const val DOUBLE_TAP = 1_000L
    private const val JUST_STARTED = 2_000L
    private const val JUST_FINISHED = 3_000L

    fun limit(lasting: Boolean) = if (lasting) DAY else SOON

    private fun latest(action: Action, taps: List<Tap>, scope: String?, now: Long) =
        taps.filter { it.kind == action.kind && it.scope == scope && it.at <= now }.maxByOrNull { it.at }

    fun face(action: Action, taps: List<Tap>, scope: String?, now: Long, fresh: Boolean = true): Face {
        val tap = latest(action, taps, scope, now)
        if (tap != null && tap.op == Op.START && tap.lasting && !tap.failed(now) && now - tap.at < UNDO) {
            return Face.Logged(tap.id, tap.variant ?: action.variant)
        }
        val waiting = tap?.takeIf { it.waiting(now) }
        val timer = action.timer?.takeUnless { waiting?.op == Op.FINISH && waiting.id == it.id }
        if (timer != null) {
            val failed = taps.any { it.op == Op.FINISH && it.id == timer.id && it.failed(now) }
            return if (timer.pausedSeconds != null) Face.Paused(timer.id, timer.pausedSeconds, failed)
            else Face.Running(timer.id, timer.started.takeIf { fresh }, failed)
        }
        if (waiting?.op == Op.START && !waiting.lasting) return Face.Running(waiting.id, waiting.at)
        val lost = taps.firstOrNull { it.kind == action.kind && it.failed(now) } ?: return Face.Ready
        return Face.Lost(lost.id, lost.op, lost.at)
    }

    fun needed(action: Action?, tap: Tap, scope: String?, now: Long): Boolean = when {
        now < tap.at -> tap.lasting
        tap.failed(now) -> now < tap.until + SHOW_FAILURE && !settledOtherwise(action, tap, scope)
        tap.answer == null -> true
        else -> now - tap.at < when (tap.op) {
            Op.START -> if (tap.lasting) UNDO else 0
            Op.FINISH -> JUST_FINISHED
            Op.UNDO, Op.DISMISS -> DOUBLE_TAP
        }
    }

    private fun settledOtherwise(action: Action?, tap: Tap, scope: String?) =
        !tap.lasting && action != null && tap.scope == scope &&
            if (tap.op == Op.START) action.timer != null else action.timer?.id != tap.id

    fun next(tap: Tap, now: Long): Long? = listOfNotNull(
        (tap.at + UNDO).takeIf { tap.op == Op.START && tap.lasting },
        tap.givesUp.takeIf { tap.answer == null },
        (tap.at + RESEND).takeIf { tap.lasting && tap.answer == null },
        (now + LOOK_AGAIN).takeIf { tap.lasting && tap.answer == null },
    ).filter { it > now }.minOrNull()

    fun overdue(tap: Tap, now: Long) = tap.lasting && tap.waiting(now) && now - tap.at >= RESEND

    fun tap(action: Action, taps: List<Tap>, scope: String, op: Op, id: String?, now: Long, newId: () -> String): Tap? {
        val face = face(action, taps, scope, now)
        val last = latest(action, taps, scope, now)
        val since = if (last == null) Long.MAX_VALUE else now - last.at
        fun tap(id: String, command: String, lasting: Boolean) =
            Tap(action.kind, scope, op, now, id, "$command&until=${now + limit(lasting)}", lasting)
        return when {
            op == Op.START && face == Face.Ready -> {
                val start = action.start ?: return null
                if (last?.op == Op.FINISH && since < JUST_FINISHED || since < DOUBLE_TAP) return null
                val new = newId()
                tap(new, "$start?at=$now&id=$new", action.instant)
                    .copy(undo = action.undo?.replace("{id}", new), variant = action.variant)
            }
            op == Op.FINISH && (face is Face.Running && face.id == id || face is Face.Paused && face.id == id) -> {
                val started = (face as? Face.Running)?.started
                if (started != null && now - started in 0 until JUST_STARTED) return null
                if (action.timer != null) tap(action.timer.id, "${action.timer.finish}?at=$now", false)
                else last?.let { tap(it.id, "${it.command.substringBefore("&until=")}&end=$now", true) }
            }
            op == Op.UNDO && face is Face.Logged && face.id == id -> {
                if (since < DOUBLE_TAP) return null
                val undo = last?.undo ?: action.undo?.replace("{id}", face.id) ?: return null
                tap(face.id, "$undo?at=$now", true)
            }
            op == Op.DISMISS && face is Face.Lost && face.id == id ->
                Tap(action.kind, scope, op, now, face.id, "", lasting = false, answer = true)
            else -> null
        }
    }
}
