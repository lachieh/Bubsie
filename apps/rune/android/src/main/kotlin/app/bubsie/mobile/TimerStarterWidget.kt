package app.bubsie.mobile

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.text.format.DateUtils
import android.util.SizeF
import android.util.TypedValue
import android.view.View
import android.widget.RemoteViews
import android.widget.Toast
import androidx.core.content.edit
import androidx.core.graphics.ColorUtils
import org.json.JSONObject
import java.util.UUID
import kotlin.math.roundToInt

internal class TimerStarterWidget : HomeWidget() {
    override val usual = SizeF(276f, 102f)

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == TAP) intent.data?.let { tap(context, it) } else super.onReceive(context, intent)
    }

    override fun build(frame: Frame, id: Int, backdrop: Boolean) = build(frame, backdrop, taps(frame.context))

    fun build(frame: Frame, backdrop: Boolean, taps: Map<String, Tap>): RemoteViews {
        val now = System.currentTimeMillis()
        val views = RemoteViews(frame.context.packageName, R.layout.timer_starter)
        val actions = frame.view.actions
        val plan = TimerLayout.plan(frame.width, frame.height - frame.top, actions.size, frame.top)
        val (first, last) = plan.buttons.first() to plan.buttons.last()
        val space = Box(first.left, first.top, last.right - first.left, last.bottom - first.top)
        val painter = frame.painter()
        frame.begin(views, backdrop, space, painter)
        val cells = actions.map { action ->
            val face = if (frame.hidden) Face.Ready else TimerTaps.face(action, taps[action.kind], now, frame.view.fresh)
            if (face == Face.Ready) ready(frame, action, plan, painter) else card(frame, action, face, plan, painter, now)
        }
        views.removeAllViews(R.id.buttons)
        views.addView(R.id.buttons, frame.group(plan.row, space, cells))
        return views
    }

    private fun send(frame: Frame, op: Op, kind: String, event: String): PendingIntent {
        val data = Uri.Builder().scheme("bubsie-timer").authority(frame.view.scope)
            .appendPath(op.name).appendPath(kind).appendPath(event).build()
        val intent = Intent(frame.context, TimerStarterWidget::class.java).setAction(TAP).setData(data)
            .addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
        return PendingIntent.getBroadcast(frame.context, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    }

    private fun ready(frame: Frame, action: Action, plan: TimerLayout.Plan, painter: WidgetPainter) =
        RemoteViews(frame.context.packageName, R.layout.timer_ready).apply {
            frame.tint(this, R.id.fill) { it.fill(action.kind) }
            frame.tint(this, R.id.edge) { edge(it, action.kind) }
            frame.image(this, R.id.words) {
                if (frame.hidden) painter.locked(action.name, Type.STRONG, 13f, plan.width - 8, plan.flat, it.muted, it.text)
                else painter.ready(action, plan, it)
            }
            val description = when {
                frame.hidden -> R.string.widget_private
                action.instant -> R.string.starter_log
                else -> R.string.starter_start
            }
            setContentDescription(R.id.start, frame.context.getString(description, action.name, action.variant))
            val sends = !frame.hidden && action.start != null
            setOnClickPendingIntent(R.id.start, if (sends) send(frame, Op.START, action.kind, NEW) else frame.tap)
        }

    private fun edge(colors: Palette, kind: String) =
        ColorUtils.compositeColors(ColorUtils.setAlphaComponent(colors.ink(kind), 0x99), colors.fill(kind))

    private fun card(
        frame: Frame, action: Action, face: Face, plan: TimerLayout.Plan, painter: WidgetPainter, now: Long,
    ): RemoteViews {
        val context = frame.context
        val layout = when {
            plan.wide -> R.layout.timer_card_wide
            plan.flat -> R.layout.timer_card_flat
            plan.tiny -> R.layout.timer_card_tiny
            plan.largestDigits == 22 -> R.layout.timer_card_short
            else -> R.layout.timer_card
        }
        val card = RemoteViews(context.packageName, layout)
        val logged = face is Face.Logged
        frame.tint(card, R.id.fill) { it.raised }
        frame.tint(card, R.id.edge) { it.line }
        val state = when (face) {
            is Face.Logged -> action.variant
            is Face.Paused -> context.getString(R.string.starter_paused)
            else -> action.running
        }
        // A stray second tap on a new timer lands here and does nothing.
        card.setContentDescription(R.id.card, if (face is Face.Running) state else "${action.name}, $state")
        if (!plan.tiny) frame.image(card, R.id.state) { painter.state(action.kind, state, plan, it) }
        if (plan.wide) frame.image(card, R.id.icon) { painter.icon(action.kind, 20f, it.ink(action.kind)) }
        if (plan.tiny && Build.VERSION.SDK_INT >= 31) {
            card.setViewLayoutHeight(R.id.done, plan.tinyDone, TypedValue.COMPLEX_UNIT_DIP)
        }
        card.setViewVisibility(R.id.clock, if (logged) View.GONE else View.VISIBLE)
        card.setViewVisibility(R.id.logged, if (logged) View.VISIBLE else View.GONE)
        when (face) {
            is Face.Running -> if (face.started == null) {
                card.setTextViewText(R.id.clock, "—")
                frame.color(card, R.id.clock, "setTextColor") { it.weak }
            } else {
                val base = SystemClock.elapsedRealtime() - (now - face.started).coerceAtLeast(0)
                card.setChronometer(R.id.clock, base, null, true)
                frame.color(card, R.id.clock, "setTextColor") { it.text }
            }
            is Face.Paused -> {
                // The same format a ticking Chronometer uses.
                card.setTextViewText(R.id.clock, DateUtils.formatElapsedTime(face.seconds))
                frame.color(card, R.id.clock, "setTextColor") { it.weak }
            }
            else -> {
                val word = context.getString(R.string.starter_logged)
                frame.image(card, R.id.logged) {
                    if (plan.slim) painter.icon("check", 20f, it.text, 2.3f)
                    else painter.label(word, plan.loggedSize(word.length), it.text)
                }
            }
        }
        if (!plan.flat) {
            val padding = (plan.clockPadding * context.resources.displayMetrics.density).roundToInt()
            card.setViewPadding(R.id.clock_area, padding, 0, padding, 0)
        }
        card.setImageViewResource(R.id.done_fill, if (logged) R.drawable.done_edge else R.drawable.done_fill)
        frame.tint(card, R.id.done_fill) { if (logged) it.border else it.primary }
        val label = context.getString(if (logged) R.string.starter_undo else R.string.starter_done)
        frame.image(card, R.id.done_words) {
            val color = if (logged) it.ink else it.onPrimary
            if (plan.icons) painter.icon(if (logged) "undo" else "check", 20f, color, 2.3f)
            else painter.label(label, 14f, color)
        }
        card.setContentDescription(R.id.finish, "$label, ${action.name}")
        val (op, event) = when (face) {
            is Face.Running -> Op.FINISH to face.id
            is Face.Paused -> Op.FINISH to face.id
            is Face.Logged -> Op.UNDO to face.id
            Face.Ready -> return card
        }
        card.setOnClickPendingIntent(R.id.finish, send(frame, op, action.kind, event))
        return card
    }

    companion object {
        private const val TAP = "app.bubsie.mobile.TIMER_TAP"
        private const val TAPS = "taps"
        private const val NEW = "new"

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
            if (context.locked()) return
            val refused = dropped.any { (kind, tap) -> view.actions.any { it.kind == kind && TimerTaps.failed(it, tap) } }
            val unanswered = dropped.any { (_, tap) -> !tap.saved && !(tap.op == Op.START && tap.instant) }
            // Something else happened first, or Bubsie never replied.
            val message = if (refused) R.string.widget_changed else if (unanswered) R.string.starter_lost else return
            Toast.makeText(context, message, Toast.LENGTH_LONG).show()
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
