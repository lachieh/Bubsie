package app.bubsie.mobile

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.util.SizeF
import android.widget.RemoteViews
import android.widget.Toast
import androidx.core.content.edit
import org.json.JSONObject
import java.util.UUID

internal class TimerStarterWidget : HomeWidget() {
    override val usual = SizeF(276f, 102f)

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == TAP) intent.data?.let { tap(context, it) } else super.onReceive(context, intent)
    }

    override fun build(frame: Frame, id: Int, backdrop: Boolean) = build(frame, backdrop, taps(frame.context))

    fun build(frame: Frame, backdrop: Boolean, taps: Map<String, Tap>): RemoteViews {
        val context = frame.context
        val now = System.currentTimeMillis()
        val views = RemoteViews(context.packageName, R.layout.timer_starter)
        frame.begin(views, backdrop)
        val buttons = frame.view.actions.map { it to if (frame.hidden) Face.Ready else TimerTaps.face(it, taps[it.kind], now) }
        val plan = TimerLayout.plan(frame.width, frame.height - frame.top, buttons.size, frame.top)
        val painter = frame.painter(plan.width, plan.height, buttons.size)
        views.removeAllViews(R.id.slots)
        fun slot(layout: Int, box: Box, set: RemoteViews.() -> Unit) {
            val slot = RemoteViews(context.packageName, layout)
            frame.place(slot, R.id.slot, box)
            slot.set()
            views.addView(R.id.slots, slot)
        }
        fun target(box: Box, description: String, tap: PendingIntent?) = slot(R.layout.timer_target, box) {
            setContentDescription(R.id.target, description)
            if (tap != null) setOnClickPendingIntent(R.id.target, tap)
        }
        buttons.forEachIndexed { i, (action, face) ->
            val box = plan.buttons[i]
            // One drawing each, so a clock stays with its card if the launcher's view is a little small.
            views.addView(R.id.slots, RemoteViews(context.packageName, R.layout.timer_button).apply {
                frame.image(this, R.id.button) { painter.button(action, face, box, plan, it, frame.hidden) }
            })
            fun send(op: Op, event: String? = null): PendingIntent {
                val data = Uri.Builder().scheme("bubsie-timer").authority(frame.view.scope)
                    .appendPath(op.name).appendPath(action.kind).appendPath(event ?: "new").build()
                val intent = Intent(context, TimerStarterWidget::class.java).setAction(TAP).setData(data)
                    .addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
                return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE)
            }
            if (frame.hidden || face == Face.Ready) {
                val start = if (frame.hidden || action.start == null) frame.tap else send(Op.START)
                val description = when {
                    frame.hidden -> context.getString(R.string.widget_private)
                    action.instant -> context.getString(R.string.starter_log, action.name, action.variant)
                    else -> context.getString(R.string.starter_start, action.name, action.variant)
                }
                target(box, description, start)
                return@forEachIndexed
            }
            val state = when (face) {
                is Face.Logged -> context.getString(R.string.starter_logged, action.name, action.variant)
                is Face.Paused -> context.getString(R.string.starter_paused, action.name)
                else -> action.running
            }
            // Holds the description. A stray second tap on a new timer does nothing.
            target(box, state, null)
            if (face !is Face.Logged) {
                val clock = when (plan.largestDigits) {
                    20 -> R.layout.timer_clock_20
                    22 -> R.layout.timer_clock_22
                    24 -> R.layout.timer_clock_24
                    else -> R.layout.timer_clock_30
                }
                slot(clock, plan.digits(box)) {
                    if (face is Face.Running) {
                        val base = SystemClock.elapsedRealtime() - (now - face.started).coerceAtLeast(0)
                        setChronometer(R.id.clock, base, null, true)
                        frame.color(this, R.id.clock, "setTextColor") { it.text }
                    } else {
                        setTextViewText(R.id.clock, (face as Face.Paused).elapsed)
                        frame.color(this, R.id.clock, "setTextColor") { it.weak }
                    }
                }
            }
            when (face) {
                is Face.Running -> target(plan.doneTouch(box), context.getString(R.string.starter_done, action.running), send(Op.FINISH, face.id))
                is Face.Paused -> target(plan.doneTouch(box), context.getString(R.string.starter_done, action.name), send(Op.FINISH, face.id))
                is Face.Logged -> target(plan.doneTouch(box), context.getString(R.string.starter_undo, action.name), send(Op.UNDO, face.id))
                Face.Ready -> Unit
            }
        }
        return views
    }

    companion object {
        private const val TAP = "app.bubsie.mobile.TIMER_TAP"
        private const val TAPS = "taps"

        /** Shows the result straight away, then sends the command the way tiles and notifications do. */
        private fun tap(context: Context, data: Uri) = synchronized(HomeWidgets) {
            if (context.locked()) return HomeWidgets.refresh(context)
            val (name, kind, event) = data.pathSegments
            val view = HomeWidgets.view(context, false)
            val action = view.actions.find { it.kind == kind }
            if (view.scope != data.host || action == null) {
                Toast.makeText(context, R.string.widget_changed, Toast.LENGTH_SHORT).show()
                return HomeWidgets.refresh(context)
            }
            val taps = taps(context)
            val now = System.currentTimeMillis()
            val tap = TimerTaps.next(action, taps[kind], Op.valueOf(name), event, now) { UUID.randomUUID().toString() }
            if (tap != null) {
                keep(context, view.scope, taps + (kind to tap))
                Controls.dispatch(context, tap.command)
            }
            HomeWidgets.refresh(context)
        }

        /** The app has handled this command. Its result is already in the saved copy. */
        fun saved(context: Context, command: String): Unit = synchronized(HomeWidgets) {
            val taps = taps(context)
            val (kind, tap) = taps.entries.find { it.value.command == command } ?: return
            val scope = HomeWidgets.store(context).getString("taps-scope", null)
            keep(context, scope, taps + (kind to tap.copy(saved = true)))
            HomeWidgets.refresh(context)
        }

        /** Drops taps that no longer change anything, and says so when one was not saved. */
        fun settle(context: Context) {
            val taps = taps(context)
            if (taps.isEmpty()) return
            val view = HomeWidgets.view(context, false)
            val now = System.currentTimeMillis()
            val (kept, dropped) = taps.entries.partition { (kind, tap) ->
                val action = view.actions.find { it.kind == kind }
                val expires = TimerTaps.expires(tap)
                action != null && now >= tap.at && expires != null && now < expires && !TimerTaps.failed(action, tap)
            }
            if (dropped.isEmpty()) return
            keep(context, view.scope, kept.associate { it.toPair() })
            val lost = dropped.any { (kind, tap) ->
                val action = view.actions.find { it.kind == kind }
                action != null && if (tap.saved) TimerTaps.failed(action, tap) else !(tap.op == Op.START && tap.instant)
            }
            if (lost && !context.locked()) Toast.makeText(context, R.string.starter_lost, Toast.LENGTH_LONG).show()
        }

        fun expires(context: Context): Long? = taps(context).values.mapNotNull(TimerTaps::expires).minOrNull()

        private fun taps(context: Context): Map<String, Tap> {
            val store = HomeWidgets.store(context)
            val saved = JSONObject(store.getString(TAPS, "{}")!!)
            if (saved.length() == 0 || store.getString("taps-scope", null) != HomeWidgets.view(context, false).scope) return emptyMap()
            return saved.keys().asSequence().associateWith { kind ->
                val tap = saved.getJSONObject(kind)
                Tap(
                    Op.valueOf(tap.getString("op")), tap.getLong("at"), tap.getString("id"), tap.getString("command"),
                    tap.getBoolean("instant"), tap.optString("undo").ifEmpty { null },
                    tap.optString("finish").ifEmpty { null }, tap.getBoolean("saved"),
                )
            }
        }

        private fun keep(context: Context, scope: String?, taps: Map<String, Tap>) = HomeWidgets.store(context).edit {
            val saved = JSONObject()
            for ((kind, tap) in taps) {
                saved.put(
                    kind, JSONObject().put("op", tap.op.name).put("at", tap.at).put("id", tap.id)
                        .put("command", tap.command).put("instant", tap.instant).put("undo", tap.undo)
                        .put("finish", tap.finish).put("saved", tap.saved)
                )
            }
            putString(TAPS, saved.toString()).putString("taps-scope", scope)
        }
    }
}
