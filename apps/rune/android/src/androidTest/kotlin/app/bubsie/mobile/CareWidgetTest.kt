package app.bubsie.mobile

import android.appwidget.AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN
import android.appwidget.AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD
import android.view.View
import android.widget.Chronometer
import android.widget.FrameLayout
import android.widget.TextView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class CareWidgetTest {
    @Test fun reusingHomeViewsOnKeyguardClearsEveryPrivateField() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val now = System.currentTimeMillis()
        val snapshot = JSONObject("""
            {"scope":"test","name":"River","started":$now,"timer":"Sleep",
             "sleeping":true,"feeding":true,"feed":"Bottle · 90 ml",
             "diaper":"Wet","sleep":"1h","observed":"Dec 28 9:53 PM"}
        """)
        fun views(category: Int, locked: Boolean, data: JSONObject = snapshot) =
            CareWidget.buildViews(context, data, "test", now, category, locked)

        instrumentation.runOnMainSync {
            val home = views(WIDGET_CATEGORY_HOME_SCREEN, false)
            val panel = home.apply(context, FrameLayout(context))
            fun text(id: Int) = panel.findViewById<TextView>(id).text.toString()
            for ((privateView, prompt) in listOf(
                views(WIDGET_CATEGORY_KEYGUARD, false) to R.string.widget_private,
                views(WIDGET_CATEGORY_KEYGUARD, true) to R.string.widget_private,
                views(WIDGET_CATEGORY_HOME_SCREEN, true) to R.string.widget_refresh,
                views(WIDGET_CATEGORY_HOME_SCREEN, true, JSONObject()) to R.string.widget_private,
                views(WIDGET_CATEGORY_HOME_SCREEN, false, JSONObject()) to R.string.widget_open,
                views(0, false) to R.string.widget_private
            )) {
                home.reapply(context, panel)
                assertEquals("River", text(R.id.baby))
                assertEquals("Feed · Bottle · 90 ml", text(R.id.feed))
                assertTrue(text(R.id.timer).contains("Sleep"))
                assertEquals(View.VISIBLE, panel.findViewById<View>(R.id.timer).visibility)
                privateView.reapply(context, panel)
                assertEquals("", text(R.id.baby))
                assertEquals(context.getString(prompt), text(R.id.feed))
                assertEquals("", text(R.id.diaper))
                assertEquals("", text(R.id.sleep))
                assertEquals("Sleep", text(R.id.nap))
                assertEquals(View.GONE, panel.findViewById<View>(R.id.actions).visibility)
                val timer = panel.findViewById<Chronometer>(R.id.timer)
                assertEquals(View.GONE, timer.visibility)
                assertEquals("", timer.text.toString())
            }
        }
    }
}
