package app.bubsie.mobile

import android.appwidget.AppWidgetProviderInfo
import java.util.concurrent.TimeUnit

internal object WidgetPolicy {
    fun showDetails(category: Int, locked: Boolean): Boolean =
        !locked && category == AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN

    // The provider is periodically redrawn even when the Rune host is suspended.
    fun showTimer(started: Long, observed: Long, now: Long): Boolean =
        started in 1..now && observed in (now - TimeUnit.MINUTES.toMillis(30) + 1)..now

    /**
     * When to set an alarm that has to reach [time] promptly. Android may deliver one late by
     * three quarters of its delay, but not at all late within ten seconds. So stop short, and
     * set the next one from there. Midnight must not leave yesterday's totals on screen, nor a
     * tap that was not saved look as if it was.
     */
    fun approach(time: Long, now: Long): Long =
        if (time - now <= 10_000) time else now + (time - now) * 55 / 100
}

internal class WidgetCommands {
    private var pending: Pair<String, Long>? = null

    @Synchronized
    fun clear() {
        pending = null
    }

    @Synchronized
    fun invalidate() {
        // Preserve only a rejection until the Activity can show feedback.
        pending = pending?.let { "" to it.second }
    }

    @Synchronized
    fun offer(action: String, scope: String, now: Long) {
        if (scope.isNotEmpty() && pending == null) pending = "$action\n$scope" to now
    }

    @Synchronized
    fun take(locked: Boolean, now: Long, resumed: Boolean): String? {
        if (locked) clear()
        if (!resumed) return null
        val (command, issued) = pending ?: return null
        pending = null
        return if (now - issued in 0..TimeUnit.MINUTES.toMillis(1)) command else ""
    }
}
