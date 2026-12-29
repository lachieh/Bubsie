package app.bubsie.mobile

import android.appwidget.AppWidgetProviderInfo
import java.util.concurrent.TimeUnit

internal object WidgetPolicy {
    fun showDetails(category: Int, locked: Boolean): Boolean =
        !locked && category == AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN

    // The provider is periodically redrawn even when the Rune host is suspended.
    fun showTimer(started: Long, observed: Long, now: Long): Boolean =
        started in 1..now && observed in (now - TimeUnit.MINUTES.toMillis(30) + 1)..now
}

internal class WidgetCommands {
    private var pending: Pair<String, Long>? = null

    fun offer(action: String, scope: String, now: Long) {
        if (scope.isNotEmpty() && pending == null) pending = "$action\n$scope" to now
    }

    fun take(locked: Boolean, now: Long): String? {
        val (command, issued) = pending ?: return null
        pending = null
        return command.takeIf { !locked && now - issued in 0..TimeUnit.MINUTES.toMillis(1) }
    }
}
