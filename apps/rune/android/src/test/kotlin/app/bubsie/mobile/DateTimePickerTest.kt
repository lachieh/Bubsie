package app.bubsie.mobile

import android.app.Activity
import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.content.DialogInterface.BUTTON_POSITIVE
import android.os.Looper
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.time.LocalDate
import java.time.ZoneId

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DateTimePickerTest {
    @Test
    fun calendarStartsOnTheSelectedDayAndReturnsTheConfirmedDay() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val results = mutableListOf<String?>()
        val dialog = activity.dateTimePicker("Birthday", "2024-01-31", "2024-03-01") {
            results.add(it)
        } as DatePickerDialog
        dialog.show()
        assertEquals(0, dialog.datePicker.month)
        assertEquals(31, dialog.datePicker.dayOfMonth)
        val max = LocalDate.of(2024, 3, 1).atStartOfDay(ZoneId.systemDefault())
        assertEquals(max.toInstant().toEpochMilli(), dialog.datePicker.maxDate)
        dialog.updateDate(2024, 1, 29)
        dialog.getButton(BUTTON_POSITIVE).performClick()
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(listOf("2024-02-29"), results)
    }

    @Test
    fun timeUsesMinutePrecisionAndBackDoesNotApplyAnEdit() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val results = mutableListOf<String?>()
        for (confirm in listOf(false, true)) {
            val dialog = activity.dateTimePicker("Start time", "13:00", null) {
                results.add(it)
            } as TimePickerDialog
            dialog.show()
            dialog.updateTime(0, 7)
            if (confirm) dialog.getButton(BUTTON_POSITIVE).performClick() else dialog.cancel()
            shadowOf(Looper.getMainLooper()).idle()
        }
        assertEquals(listOf(null, "00:07"), results)
    }
}
