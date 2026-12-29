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
import kotlin.math.max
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
        frame.begin(views, backdrop)
        val stats = frame.view.stats
        val height = frame.height - frame.top
        val plan = StatsLayout.plan(frame.width, height, stats.size)
        val pages = stats.size - plan.count + 1
        val painter = frame.painter(plan.usedWidth, plan.usedHeight, if (page == from) 1 else 2)
        val shapes = WidgetCore.design.shapes
        val fit = StatsLayout.fit(stats.map { it.text }, plan.width, plan.height, shapes, painter)
        // A redraw puts the current page in both places, so whichever one a launcher shows stays still.
        for ((view, shown) in listOf(R.id.page_from to from, R.id.page_to to page)) {
            val first = shown.mod(pages)
            val some = stats.subList(first, first + plan.count)
            val lines = fit.stats.subList(first, first + plan.count)
            frame.image(views, view) { painter.stats(some, lines, plan, frame.top, height, it, frame.hidden) }
            views.setContentDescription(view, frame.context.describe(frame.hidden, some))
        }
        if (page != from) {
            views.setDisplayedChild(R.id.pages, 0)
            views.setDisplayedChild(R.id.pages, 1)
        }
        val paged = pages > 1 && !frame.hidden
        for (view in listOf(R.id.dots, R.id.next_area)) views.setViewVisibility(view, if (paged) View.VISIBLE else View.GONE)
        if (paged) {
            frame.image(views, R.id.dots) { painter.dots(stats, page.mod(pages), plan, frame.top, height, it) }
            val middle = WidgetPainter.dotsLeft(plan) + StatsLayout.PILL / 2
            val left = min(max(0f, middle - TimerLayout.TOUCH / 2), max(0f, frame.width - TimerLayout.TOUCH))
            frame.place(views, R.id.next_area, Box(left, frame.top, min(TimerLayout.TOUCH, frame.width), height))
            val next = Intent(frame.context, DayStatsWidget::class.java).setAction(NEXT)
                .setData(Uri.parse("bubsie-stats://next/$id")).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
            val tap = PendingIntent.getBroadcast(frame.context, 0, next, PendingIntent.FLAG_IMMUTABLE)
            views.setOnClickPendingIntent(R.id.next, tap)
        }
        return views
    }

    private fun Context.describe(hidden: Boolean, stats: List<Stat>) =
        if (hidden) getString(R.string.widget_private) else stats.joinToString("\n") { it.spoken }

    companion object {
        private const val NEXT = "app.bubsie.mobile.NEXT_STATS"
        private var moving: Int? = null
    }
}
