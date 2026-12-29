package app.bubsie.mobile

import android.appwidget.AppWidgetProviderInfo
import org.junit.Assert.*
import org.junit.Test

class WidgetPolicyTest {
    @Test fun onlyUnlockedHomeCanShowDetails() {
        val home = AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN
        assertTrue(WidgetPolicy.showDetails(home, false))
        assertFalse(WidgetPolicy.showDetails(home, true))
        assertFalse(WidgetPolicy.showDetails(AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD, false))
        assertFalse(WidgetPolicy.showDetails(0, false))
    }

    @Test fun staleOrFutureTimersAreHidden() {
        assertTrue(WidgetPolicy.showTimer(1, 100, 101))
        assertFalse(WidgetPolicy.showTimer(1, 100, 1_800_100))
        assertFalse(WidgetPolicy.showTimer(1, 100, 99))
        assertFalse(WidgetPolicy.showTimer(102, 100, 101))
    }

    @Test fun commandsAreSingleUseAndExpireWhileLoading() {
        val commands = WidgetCommands()
        commands.offer("sleep", "baby", 10)
        commands.offer("feed", "other", 12)
        assertEquals("sleep\nbaby", commands.take(false, 8010))
        assertNull(commands.take(false, 8011))
        commands.offer("diaper", "baby", 20)
        assertNull(commands.take(true, 21))
        assertNull(commands.take(false, 22))
        commands.offer("wake", "baby", 30)
        assertNull(commands.take(false, 60031))
    }
}
