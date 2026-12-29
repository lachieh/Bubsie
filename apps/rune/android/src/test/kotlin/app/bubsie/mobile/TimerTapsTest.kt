package app.bubsie.mobile

import org.junit.Assert.*
import org.junit.Test

class TimerTapsTest {
    private val running = Timer("new", 1000, null, "s/feed/new/live/finish")

    private fun action(timer: Timer? = null, instant: Boolean = false) = Action(
        "feed", "Feed", "Bottle", "Feeding", instant,
        if (timer == null) "s/feed/old/log/x" else null, if (timer == null) "s/feed/{id}/undo" else null, timer,
    )

    private fun tap(action: Action, taps: List<Tap>, op: Op, id: String?, now: Long, new: String = "new") =
        TimerTaps.tap(action, taps, "s", op, id, now) { new }

    private fun face(action: Action, tap: Tap?, now: Long, fresh: Boolean = true) =
        TimerTaps.face(action, listOfNotNull(tap), "s", now, fresh)

    private fun needed(tap: Tap, now: Long, action: Action? = action()) = TimerTaps.needed(action, tap, "s", now)

    private fun start(now: Long = 1000) = tap(action(), emptyList(), Op.START, null, now)!!
    private fun log(now: Long = 1000) = tap(action(instant = true), emptyList(), Op.START, null, now)!!

    @Test fun aStartShowsAtOnceAndKeepsItsTimeWhenTheAppAgrees() {
        val start = start()
        assertEquals("s/feed/old/log/x?at=1000&id=new&until=19000", start.command)
        val shown = Face.Running("new", 1000)
        assertEquals(shown, face(action(), start, 1500))
        assertEquals(shown, face(action(running), start, 1500))
        assertEquals(shown, face(action(running), start.copy(answer = true), 1500))
    }

    @Test fun doneWaitsTwoSecondsSoADoubleTapCannotStopATimer() {
        val start = start()
        assertNull(tap(action(), listOf(start), Op.START, null, 1100))
        assertNull(tap(action(), listOf(start), Op.FINISH, "new", 2999))
        assertNull(tap(action(running), emptyList(), Op.FINISH, "new", 2999))
        val done = tap(action(running), listOf(start), Op.FINISH, "new", 3000)!!
        assertEquals("s/feed/new/live/finish?at=3000&until=21000", done.command)
        assertEquals(Face.Ready, face(action(running), done, 3100))
        // The second tap of a double tap on Done lands on the button that replaced it.
        val saved = done.copy(answer = true)
        assertNull(tap(action(), listOf(done), Op.START, null, 3200))
        assertTrue(needed(saved, 5999))
        assertNull(tap(action(), listOf(saved), Op.START, null, 5999))
        assertNotNull(tap(action(), listOf(saved), Op.START, null, 6000))
        assertFalse(needed(saved, 6000))
    }

    @Test fun aTimerFinishedBeforeBubsieAnswersIsSentWholeAndLasts() {
        val done = tap(action(), listOf(start()), Op.FINISH, "new", 4000)!!
        // Bubsie can save this whether or not the start ever reaches it.
        assertEquals("s/feed/old/log/x?at=1000&id=new&end=4000&until=86404000", done.command)
        assertEquals("new", done.id)
        assertTrue(done.lasting)
        val hour = 3_600_000L
        assertEquals(Face.Ready, face(action(), done, hour))
        // The start got through but the end has not. It is still over.
        assertEquals(Face.Ready, face(action(running), done, hour))
        assertTrue(needed(done, hour))
        assertEquals(Face.Lost("new", Op.FINISH, 4000), face(action(), done.copy(answer = false), hour))
    }

    @Test fun aStartTheAppRefusesOrNeverAnswersIsRolledBack() {
        val start = start()
        val refused = start.copy(answer = false)
        assertEquals(Face.Lost("new", Op.START, 1000), face(action(), refused, 1500))
        assertTrue(refused.failed(1500))
        assertFalse(start.failed(20_999))
        assertEquals(Face.Running("new", 1000), face(action(), start, 20_999))
        assertEquals(Face.Lost("new", Op.START, 1000), face(action(), start, 21_000))
        assertTrue(start.failed(21_000))
        assertEquals(Face.Ready, face(action(), start.copy(answer = true), 21_000))
        // Bubsie stops accepting it first, so it cannot start behind the widget's back.
        assertEquals(19_000L, start.command.substringAfter("until=").toLong())
        val done = tap(action(running), emptyList(), Op.FINISH, "new", 9000)!!
        // The timer is back, and says why.
        val live = Face.Running("new", 1000, failed = true)
        assertEquals(live, face(action(running), done, 29_000))
        assertEquals(live, face(action(running), done.copy(answer = false), 9500))
        assertTrue(needed(done, 29_000, action(running)))
        assertFalse(needed(done, 29_000, action()))
    }

    @Test fun anotherCaregiversTimerReplacesATapThatLost() {
        val theirs = Timer("theirs", 900, null, "s/feed/theirs/live/finish")
        assertEquals(Face.Running("theirs", 900), face(action(theirs), start(), 1500))
        val done = tap(action(running), emptyList(), Op.FINISH, "new", 4000)!!
        assertEquals(Face.Running("theirs", 900), face(action(theirs), done, 4100))
    }

    @Test fun aLoggedDiaperOffersUndoForEightSeconds() {
        val log = log()
        // Once shown as logged, it can still be saved a day late.
        assertEquals("s/feed/old/log/x?at=1000&id=new&until=86401000", log.command)
        assertEquals(Face.Logged("new", "Bottle"), face(action(instant = true), log, 8999))
        assertEquals(Face.Logged("new", "Bottle"), face(action(instant = true), log.copy(answer = true), 8999))
        assertEquals(Face.Ready, face(action(instant = true), log, 9000))
        // Neither half of a double tap logs twice or undoes the entry.
        assertNull(tap(action(instant = true), listOf(log), Op.START, null, 1200))
        assertNull(tap(action(instant = true), listOf(log), Op.UNDO, "new", 1999))
        val undo = tap(action(instant = true), listOf(log), Op.UNDO, "new", 2000)!!
        assertEquals("s/feed/new/undo?at=2000&until=86402000", undo.command)
        assertEquals(Face.Ready, face(action(instant = true), undo, 2100))
        assertNull(tap(action(instant = true), listOf(undo), Op.START, null, 2999))
        assertNotNull(tap(action(instant = true), listOf(undo), Op.START, null, 3000))
        assertNull(tap(action(instant = true), listOf(log), Op.UNDO, "new", 9000))
        assertNull(tap(action(instant = true), listOf(log), Op.UNDO, "someone-else", 3000))
    }

    @Test fun aLoggedDiaperIsRememberedUntilBubsieAnswers() {
        val log = log()
        val hours = 23 * 3_600_000L
        assertTrue(needed(log, hours))
        assertFalse(log.failed(hours))
        // Looked at again soon, and sent again if a reboot has lost its job.
        assertEquals(9000L, TimerTaps.next(log, 1500))
        assertEquals(21_000L, TimerTaps.next(log, 9000))
        assertEquals(30_000L + 5 * 60_000, TimerTaps.next(log, 30_000))
        assertFalse(TimerTaps.overdue(log, 20_999))
        assertTrue(TimerTaps.overdue(log, 21_000))
        val saved = log.copy(answer = true)
        assertTrue(needed(saved, 8999))
        assertFalse(needed(saved, 9000))
        assertFalse(TimerTaps.overdue(saved, hours))
        assertNull(TimerTaps.next(saved, 9000))
        // Another can be logged meanwhile, without losing the first.
        val second = tap(action(instant = true), listOf(log), Op.START, null, 60_000, "second")!!
        assertEquals(Face.Logged("second", "Bottle"), TimerTaps.face(action(instant = true), listOf(log, second), "s", 61_000))
    }

    @Test fun aDiaperThatCouldNotBeSavedSaysSoUntilDismissed() {
        val lost = log().copy(answer = false)
        val shown = Face.Lost("new", Op.START, 1000)
        assertEquals(shown, face(action(instant = true), lost, 1500))
        assertTrue(needed(lost, 86_400_000))
        assertEquals(shown, face(action(instant = true), lost, 86_400_000))
        // Never answered at all: too late to save, and only then reported.
        val silent = lost.copy(answer = null)
        val last = silent.until
        assertEquals(Face.Ready, face(action(instant = true), silent, last))
        assertEquals(shown, face(action(instant = true), silent, last + 2_000))
        assertFalse(TimerTaps.overdue(silent, last + 2_000))
        // Even after choosing another baby, whose own taps are separate.
        assertEquals(shown, TimerTaps.face(action(instant = true), listOf(lost), "other", 5000))
        assertNull(tap(action(instant = true), listOf(lost), Op.START, null, 9000))
        val ok = tap(action(instant = true), listOf(lost), Op.DISMISS, "new", 9000)!!
        // Its double tap must not log a diaper.
        assertEquals(Face.Ready, face(action(instant = true), ok, 9100))
        assertNull(tap(action(instant = true), listOf(ok), Op.START, null, 9999))
        assertNotNull(tap(action(instant = true), listOf(ok), Op.START, null, 10_000))
        assertFalse(needed(ok, 10_000))
        // Nothing is hidden behind a timer that needs its button.
        assertEquals(Face.Running("new", 1000), face(action(running), lost, 9000))
    }

    @Test fun anUndoThatBubsieDidNotCarryOutIsNotTakenAsDone() {
        val undo = tap(action(instant = true), listOf(log()), Op.UNDO, "new", 2000)!!
        assertTrue(undo.lasting && needed(undo, 80_000_000))
        assertEquals(Face.Lost("new", Op.UNDO, 2000), face(action(instant = true), undo.copy(answer = false), 2500))
        assertFalse(needed(undo.copy(answer = true), 3000))
    }

    @Test fun anOldCopyHidesTheTimeButStillOffersDone() {
        assertEquals(Face.Running("new", null), face(action(running), null, 9_000_000, fresh = false))
        assertNotNull(tap(action(running), emptyList(), Op.FINISH, "new", 9_000_000))
        // A timer this widget has just started is not in doubt.
        assertEquals(Face.Running("new", 1000), face(action(), start(), 1500, fresh = false))
    }

    @Test fun aPausedTimerIsFrozenButCanBeFinished() {
        val paused = Timer("new", 1000, 491, "s/feed/new/paused/finish")
        assertEquals(Face.Paused("new", 491), face(action(paused), null, 5000))
        assertEquals("s/feed/new/paused/finish?at=5000&until=23000", tap(action(paused), emptyList(), Op.FINISH, "new", 5000)!!.command)
        assertNull(tap(action(paused), emptyList(), Op.FINISH, "other", 5000))
        assertNull(tap(action(paused), emptyList(), Op.START, null, 5000))
    }

    @Test fun nothingIsSentWithoutACurrentCommandOrShownForAnotherBaby() {
        val signedOut = Action("feed", "Feed", "Bottle", "Feeding", false, null, null, null)
        assertNull(tap(signedOut, emptyList(), Op.START, null, 1000))
        assertNull(tap(action(), emptyList(), Op.FINISH, "new", 1000))
        assertEquals(Face.Ready, TimerTaps.face(action(), listOf(start()), "other", 1500))
        // The clock moved back. A timer is let go, a logged diaper is not.
        assertEquals(Face.Ready, face(action(), start(5000), 4000))
        assertFalse(needed(start(5000), 4000))
        assertTrue(needed(log(5000), 4000))
    }
}
