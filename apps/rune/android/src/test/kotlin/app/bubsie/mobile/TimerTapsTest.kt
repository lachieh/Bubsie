package app.bubsie.mobile

import org.junit.Assert.*
import org.junit.Test

class TimerTapsTest {
    private fun action(
        last: String? = "old", timer: Timer? = null, instant: Boolean = false,
    ) = Action(
        "feed", "Feed", "Bottle", "Feeding", instant, last,
        if (timer == null) "s/feed/$last/log/x" else null, if (timer == null) "s/feed/{id}/live/finish" else null,
        if (timer == null) "s/feed/{id}/undo" else null, timer,
    )

    private fun next(action: Action, tap: Tap?, op: Op, id: String?, now: Long) = TimerTaps.next(action, tap, op, id, now) { "new" }
    private val running = Timer("new", 1000, null, "s/feed/new/live/finish")

    @Test fun aStartShowsAtOnceAndKeepsItsTimeWhenTheAppAgrees() {
        val start = next(action(), null, Op.START, null, 1000)!!
        assertEquals("s/feed/old/log/x?at=1000&id=new", start.command)
        val shown = TimerTaps.face(action(), start, 1500)
        assertEquals(Face.Running("new", 1000, "s/feed/new/live/finish"), shown)
        assertEquals(shown, TimerTaps.face(action("new", running), start, 1500))
        assertEquals(shown, TimerTaps.face(action("new", running), start.copy(saved = true), 1500))
    }

    @Test fun doneWaitsTwoSecondsSoADoubleTapCannotStopATimer() {
        val start = next(action(), null, Op.START, null, 1000)!!
        assertNull(next(action(), start, Op.START, null, 1100))
        assertNull(next(action(), start, Op.FINISH, "new", 2999))
        assertNull(next(action("new", running), null, Op.FINISH, "new", 2999))
        // Works before the app has even started.
        val done = next(action(), start, Op.FINISH, "new", 3000)!!
        assertEquals("s/feed/new/live/finish?at=3000", done.command)
        assertEquals(Face.Ready, TimerTaps.face(action(), done, 3100))
        assertEquals(Face.Ready, TimerTaps.face(action("new", running), done, 3100))
        // The second tap of a double tap on Done lands on the button that replaced it.
        assertNull(next(action(), done, Op.START, null, 3200))
        assertNull(next(action("new"), done.copy(saved = true), Op.START, null, 5999))
        assertNotNull(next(action("new"), done.copy(saved = true), Op.START, null, 6000))
    }

    @Test fun aTapTheAppRefusesOrNeverAnswersIsRolledBack() {
        val start = next(action(), null, Op.START, null, 1000)!!
        val refused = start.copy(saved = true)
        assertTrue(TimerTaps.failed(action(), refused))
        assertEquals(Face.Ready, TimerTaps.face(action(), refused, 1500))
        assertFalse(TimerTaps.failed(action(), start))
        assertEquals(Face.Ready, TimerTaps.face(action(), start, 1000 + TimerTaps.WAIT))
        val done = next(action("new", running), null, Op.FINISH, "new", 9000)!!
        val live = Face.Running("new", 1000, "s/feed/new/live/finish")
        assertEquals(live, TimerTaps.face(action("new", running), done, 9000 + TimerTaps.WAIT))
        assertEquals(live, TimerTaps.face(action("new", running), done.copy(saved = true), 9500))
        assertTrue(TimerTaps.failed(action("new", running), done.copy(saved = true)))
    }

    @Test fun anotherCaregiversTimerReplacesATapThatLost() {
        val start = next(action(), null, Op.START, null, 1000)!!
        val theirs = Timer("theirs", 900, null, "s/feed/theirs/live/finish")
        assertEquals(Face.Running("theirs", 900, theirs.finish), TimerTaps.face(action("theirs", theirs), start, 1500))
        val done = Tap(Op.FINISH, 1500, "new", "x", false, null, null)
        assertEquals(Face.Running("theirs", 900, theirs.finish), TimerTaps.face(action("theirs", theirs), done, 1600))
    }

    @Test fun aLoggedDiaperOffersUndoForEightSeconds() {
        val log = next(action(instant = true), null, Op.START, null, 1000)!!
        val logged = Face.Logged("new", "s/feed/new/undo")
        assertEquals(logged, TimerTaps.face(action(instant = true), log, 8999))
        assertEquals(logged, TimerTaps.face(action("new", instant = true), log.copy(saved = true), 8999))
        assertEquals(Face.Ready, TimerTaps.face(action("new", instant = true), log, 9000))
        assertEquals(9000L, TimerTaps.expires(log.copy(saved = true)))
        // Neither half of a double tap logs twice or undoes the entry.
        assertNull(next(action(instant = true), log, Op.START, null, 1200))
        assertNull(next(action(instant = true), log, Op.UNDO, "new", 1999))
        val undo = next(action(instant = true), log, Op.UNDO, "new", 2000)!!
        assertEquals("s/feed/new/undo?at=2000", undo.command)
        assertEquals(Face.Ready, TimerTaps.face(action("new", instant = true), undo, 2100))
        assertNull(next(action("old", instant = true), undo, Op.START, null, 2999))
        assertNotNull(next(action("old", instant = true), undo, Op.START, null, 3000))
        assertNull(next(action("new", instant = true), log, Op.UNDO, "new", 9000))
        assertNull(next(action("new", instant = true), log, Op.UNDO, "someone-else", 3000))
    }

    @Test fun anOldCopyHidesTheTimeButStillOffersDone() {
        val old = TimerTaps.face(action("new", running), null, 9_000_000, fresh = false)
        assertEquals(Face.Running("new", null, "s/feed/new/live/finish"), old)
        assertNotNull(next(action("new", running), null, Op.FINISH, "new", 9_000_000))
        // A timer this widget has just started is not in doubt.
        val start = next(action(), null, Op.START, null, 1000)!!
        assertEquals(1000L, (TimerTaps.face(action(), start, 1500, fresh = false) as Face.Running).started)
    }

    @Test fun aPausedTimerIsFrozenButCanBeFinished() {
        val paused = Timer("new", 1000, 491, "s/feed/new/paused/finish")
        assertEquals(Face.Paused("new", 491, paused.finish), TimerTaps.face(action("new", paused), null, 5000))
        assertEquals("s/feed/new/paused/finish?at=5000", next(action("new", paused), null, Op.FINISH, "new", 5000)!!.command)
        assertNull(next(action("new", paused), null, Op.FINISH, "other", 5000))
        assertNull(next(action("new", paused), null, Op.START, null, 5000))
    }

    @Test fun nothingIsSentWithoutACurrentCommandOrAfterTheClockMovesBack() {
        val signedOut = Action("feed", "Feed", "Bottle", "Feeding", false, null, null, null, null, null)
        assertNull(next(signedOut, null, Op.START, null, 1000))
        assertNull(next(action(), null, Op.FINISH, "new", 1000))
        val start = next(action(), null, Op.START, null, 5000)!!
        assertEquals(Face.Ready, TimerTaps.face(action(), start, 4000))
    }
}
