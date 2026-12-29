package app.bubsie.mobile

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import kotlin.math.min

internal class DayStatsWidget : HomeWidget() {
    override val usual = SizeF(276f, 102f)

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != NEXT) return super.onReceive(context, intent)
        val id = intent.data?.lastPathSegment?.toIntOrNull() ?: return
        // Reopens on the new page wherever Android draws this next.
        val still = Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
        HomeWidgets.setPage(context, id, HomeWidgets.page(context, id) + 1)
        moving = id.takeUnless { still }
        HomeWidgets.refresh(context)
        moving = null
    }

    override fun build(frame: Frame, id: Int, backdrop: Boolean): RemoteViews {
        val page = HomeWidgets.page(frame.context, id)
        return build(frame, id, backdrop, page, if (moving == id) page - 1 else page)
    }

    /** Slides from one page to another when they differ. */
    fun build(frame: Frame, id: Int, backdrop: Boolean, page: Int, from: Int): RemoteViews {
        val views = RemoteViews(frame.context.packageName, R.layout.day_stats)
        val stats = frame.view.stats
        val plan = StatsLayout.plan(frame.width, frame.height - frame.top, stats.size)
        val pages = stats.size - plan.count + 1
        val painter = frame.painter(min(pages, 2))
        val fit = StatsLayout.fit(stats.map { it.text }, plan.width, plan.height, WidgetCore.design.shapes, painter)
        val left = (plan.span - plan.usedWidth) / 2
        val top = frame.top + (frame.height - frame.top - plan.usedHeight) / 2
        val space = Box(left, top, plan.usedWidth, plan.usedHeight)
        val right = if (pages > 1 && !frame.hidden) plan.dots + StatsLayout.PILL else space.right
        frame.begin(views, backdrop, Box(left, top, right - left, plan.usedHeight), painter)
        val blobs = stats.mapIndexed { i, stat -> blob(frame, stat, fit.stats[i], plan, painter) }
        fun show(place: Int, page: Int) {
            views.removeAllViews(place)
            views.addView(place, frame.group(plan.row, space, blobs.subList(page, page + plan.count)))
        }
        val paged = pages > 1
        views.setViewVisibility(R.id.pages, if (paged) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.page_only, if (paged) View.GONE else View.VISIBLE)
        for (view in listOf(R.id.dots_area, R.id.next_area)) {
            views.setViewVisibility(view, if (paged && !frame.hidden) View.VISIBLE else View.GONE)
        }
        if (!paged) {
            for (view in listOf(R.id.page_from, R.id.page_to)) views.removeAllViews(view)
            show(R.id.page_only, 0)
            return views
        }
        views.removeAllViews(R.id.page_only)
        // A redraw puts the current page in both places, so whichever one a launcher shows stays still.
        show(R.id.page_from, from.mod(pages))
        show(R.id.page_to, page.mod(pages))
        if (page != from) {
            views.setDisplayedChild(R.id.pages, 0)
            views.setDisplayedChild(R.id.pages, 1)
        }
        if (frame.hidden) return views
        val first = page.mod(pages)
        val height = frame.height - frame.top
        frame.image(views, R.id.dots) { painter.dots(stats, first until first + plan.count, it) }
        // Both hang from the right edge, where the dots are at every size.
        val dotsRight = plan.dots + StatsLayout.PILL
        frame.place(views, R.id.dots_area, Box(0f, frame.top, dotsRight, height))
        val touchRight = min(frame.width, dotsRight + (TimerLayout.TOUCH - StatsLayout.PILL) / 2)
        frame.place(views, R.id.next_area, Box(0f, frame.top, touchRight, height))
        val next = Intent(frame.context, DayStatsWidget::class.java).setAction(NEXT)
            .setData(Uri.parse("bubsie-stats://next/$id")).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
        views.setOnClickPendingIntent(R.id.next, PendingIntent.getBroadcast(frame.context, 0, next, PendingIntent.FLAG_IMMUTABLE))
        return views
    }

    private fun blob(
        frame: Frame, stat: Stat, lines: List<StatsLayout.Line>, plan: StatsLayout.Plan, painter: WidgetPainter,
    ) = RemoteViews(frame.context.packageName, R.layout.stat_blob).apply {
        setImageViewBitmap(R.id.blob, painter.blob(WidgetCore.design.shapes[stat.shape], plan.width, plan.height))
        frame.tint(this, R.id.blob) { it.fill(stat.kind) }
        frame.image(this, R.id.words) {
            if (frame.hidden) painter.locked(stat.text.title.uppercase(), Type.LABEL, 12f, plan.width - 12, false, it.muted, it.muted)
            else painter.words(lines, it, it.ink(stat.kind))
        }
        val description = if (frame.hidden) frame.context.getString(R.string.widget_private) else stat.spoken
        setContentDescription(R.id.words, description)
    }

    companion object {
        private const val NEXT = "app.bubsie.mobile.NEXT_STATS"
        private var moving: Int? = null
    }
}
