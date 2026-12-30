package app.bubsie.mobile

import android.app.DatePickerDialog
import android.app.Dialog
import android.app.TimePickerDialog
import android.content.Context
import android.text.format.DateFormat
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId

internal fun Context.dateTimePicker(
    label: String,
    value: String,
    max: String?,
    finish: (String?) -> Unit,
): Dialog {
    var selection: String? = null
    val dialog = if (max == null) {
        val time = LocalTime.parse(value)
        TimePickerDialog(this, { _, hour, minute ->
            selection = LocalTime.of(hour, minute).toString()
        }, time.hour, time.minute, DateFormat.is24HourFormat(this))
    } else {
        val day = LocalDate.parse(value)
        DatePickerDialog(this, { _, year, month, date ->
            selection = LocalDate.of(year, month + 1, date).toString()
        }, day.year, day.monthValue - 1, day.dayOfMonth).apply {
            datePicker.maxDate = LocalDate.parse(max).atStartOfDay(ZoneId.systemDefault())
                .toInstant().toEpochMilli()
        }
    }
    dialog.setTitle(label)
    dialog.setOnDismissListener { finish(selection) }
    return dialog
}
