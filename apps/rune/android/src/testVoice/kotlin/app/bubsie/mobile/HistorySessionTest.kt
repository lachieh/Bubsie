package app.bubsie.mobile

import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class HistorySessionTest {
    private val question = "look at full logs, when was most recent poo"
    private val latest = Lookup("latest", "soiled")
    private val anchor = JSONObject("""{"subject":"soiled","id":"secret-id","at":"private-time"}""")
    private val found = Answer("Robin’s last dirty diaper.", true, anchor, "private-clock")
    private val session = HistorySession()

    private fun Lookup.prediction(): Search {
        val json = """{"operation":"$operation","subject":"$subject","period":"$period","then":"$then"}"""
        val typed = Search(operation, subject, period, then)
        assertEquals(typed, NanoTask.LOOKUP.decode(json))
        return typed
    }

    private fun prediction(input: String, lookup: Lookup): Care.Read? =
        session.lookup(input, lookup.prediction())?.let { Care.Read("lookup", it) }

    private suspend fun HistorySession.search(input: String, lookup: Lookup) = interpret(input, null) {
        when (it.task) {
            NanoTask.ROUTE -> Route("lookup")
            NanoTask.LOOKUP -> lookup.prediction()
            else -> error("Unexpected task")
        }
    }

    @Test fun aPooQuestionCannotAnswerWithAFeedOrAnArbitraryPeriod() = runTest {
        for (action in listOf("lastFeed", "diapers", "elapsed", "lastSide", "overnight", "missed", "sleep")) {
            assertNull(action, session.interpret(question, null) {
                if (it.task == NanoTask.ROUTE) Route("summary") else Summary(action)
            })
        }
        for (wrong in listOf(
            latest.copy(subject = "feed"), latest.copy(subject = "diaper"), latest.copy(subject = "wet"),
            latest.copy(operation = "count"), latest.copy(period = "today"), latest.copy(operation = "previous"),
            latest.copy(then = "and"), latest.copy(then = "after"), latest.copy(operation = "next"),
        )) {
            assertNull(wrong.toString(), session.search(question, wrong))
        }
        val attempts = mutableListOf<NanoRequest>()
        val result = session.interpret(question, null) {
            attempts.add(it)
            when {
                it.task == NanoTask.ROUTE -> Route("lookup")
                it.plainJson -> latest.prediction()
                else -> latest.copy(subject = "feed").prediction()
            }
        }
        assertEquals(latest, (result as Care.Read).lookup)
        assertEquals(3, attempts.size)
        assertTrue(attempts.last().plainJson && attempts.last().readOnly)
    }

    @Test fun retriesAreBoundedAndCannotCreateOrChangeWrites() = runTest {
        var attempts = 0
        assertNull(session.interpret("a confusing request", null) {
            attempts++
            if (it.task == NanoTask.ROUTE) Route("lookup")
            else if (it.plainJson) Entry("diaper", "wet") else null
        })
        assertEquals(3, attempts)
        val missing = Care.parse("bottle", "") as Care.Missing
        assertNull(session.interpret("90 ml", missing) {
            attempts++
            latest.prediction()
        })
        assertEquals(4, attempts)
        assertTrue(session.interpret("She just woke up. How long was that nap?", null) {
            if (it.task == NanoTask.ROUTE) Route("timer") else TimerChange("finishSleep")
        } is Care.Write)
    }

    @Test fun countValidatesTheSubjectAndLengthAndRefusesExtraFields() {
        val input = "How many times has she pooed in the last three days?"
        val count = Lookup("count", "soiled", "3d")
        assertEquals(count, (prediction(input, count) as Care.Read).lookup)
        for (invalid in listOf(count.copy(operation = "latest"), count.copy(period = "all"),
            count.copy(period = "4d"), count.copy(subject = "feed"))) assertNull(prediction(input, invalid))
        for (period in listOf("0d", "32d", "169h", "3weeks", "3m", "-2h", "undefined", "3d\n")) {
            assertNull(period, prediction("how many dirty diapers?", count.copy(period = period)))
        }
        assertNull(prediction("how many?", count.copy(subject = "all")))
        assertNull(prediction("how many?", count.copy(then = "log")))
        assertNull(prediction("how many?", count.copy(operation = "duration")))
        for (extra in listOf("\"period\":\"all\"", "\"then\":\"and\"", "\"id\":\"other\"",
            "\"asOf\":\"today\"", "\"anchor\":{}", "\"baby\":\"Robin\"")) {
            val output = """{"operation":"count","subject":"soiled","period":"3d","then":"done",$extra}"""
            assertNull(NanoTask.LOOKUP.decode(output))
        }
    }

    @Test fun previousRequiresTheSameSubjectAndExpiresOrClears() = runTest {
        var clock = 0L
        val history = HistorySession { clock }
        val input = "When did she last poo before that?"
        val previous = Lookup("previous", "soiled")
        suspend fun followUp() = history.search(input, previous)
        suspend fun remember() = history.run(latest, { _, _, _ -> found }) { error("One read only") }
        assertNull(followUp())
        remember()
        assertEquals(previous, (followUp() as Care.Read).lookup)
        val other = "When did she last eat before that?"
        assertNull(history.search(other, Lookup("previous", "feed")))
        val answer = history.run(previous, { _, ref, _ ->
            assertSame(anchor, ref)
            Answer("No previous result.", true)
        }) { error("One read only") }
        assertTrue(answer.success)
        assertNull(followUp())
        remember()
        clock += 120_000
        assertNull(followUp())
        assertFalse(history.run(previous, { _, _, _ -> error("Expired") }) { error("Expired") }.success)
        remember()
        history.clear()
        assertNull(followUp())
    }

    @Test fun aSleepComparisonUsesTwoWindowsOnOneClock() = runTest {
        val input = "Has she slept more today than yesterday?"
        val today = Lookup("duration", "sleep", "today", "compare")
        val yesterday = Lookup("duration", "sleep", "yesterday")
        assertNull(session.search(input, today.copy(then = "done")))
        assertNull(prediction(input, today.copy(operation = "count")))
        val intent = session.search(input, today) as Care.Read
        val calls = mutableListOf<Lookup>()
        val answer = session.run(intent.lookup!!, { lookup, ref, clock ->
            assertNull(ref)
            calls.add(lookup)
            if (lookup == today) {
                assertNull(clock)
                Answer("Robin slept for 57 minutes today.", true, asOf = "fixed", metric = 3420)
            } else {
                assertEquals("fixed", clock)
                Answer("Robin slept for 2 hours yesterday.", true, asOf = "fixed", metric = 7200)
            }
        }) {
            assertTrue(it.contains("3420 seconds"))
            assertFalse(it.contains("Robin"))
            (prediction(input, yesterday) as Care.Read).lookup
        }
        assertEquals(listOf(today, yesterday), calls)
        assertTrue(answer.success)
        assertTrue(answer.text.endsWith("Today had 1 hour and 3 minutes less."))
    }

    @Test fun onlyTheJournalReceivesTheBottleReferenceAndClock() = runTest {
        val input = "How long after her last bottle did she fall asleep?"
        val bottle = Lookup("latest", "bottle", then = "after")
        val sleep = Lookup("next", "sleep")
        val ref = JSONObject(anchor.toString()).put("subject", "bottle")
        assertNull(session.search(input, bottle.copy(subject = "sleep")))
        val first = session.search(input, bottle) as Care.Read
        val calls = mutableListOf<Lookup>()
        val answer = session.run(first.lookup!!, { lookup, anchor, clock ->
            calls.add(lookup)
            if (lookup == bottle) found.copy(text = "Robin had 90 ml.", anchor = ref)
            else {
                assertSame(ref, anchor)
                assertEquals("private-clock", clock)
                Answer("Robin slept 17 minutes later.", true)
            }
        }) { context ->
            for (hidden in listOf("Robin", "90 ml", "secret-id", "private-time", "private-clock")) {
                assertFalse(context.contains(hidden))
            }
            (prediction(input, sleep) as Care.Read).lookup
        }
        assertEquals(listOf(bottle, sleep), calls)
        assertEquals("Robin had 90 ml. Robin slept 17 minutes later.", answer.text)
    }

    @Test fun rejectMismatchesThirdCallsAndWritesWithoutReturningAPartialAnswer() = runTest {
        val first = Lookup("count", "soiled", "today", "compare")
        val second = first.copy(period = "yesterday", then = "done")
        for (bad in listOf(null, first.copy(then = "done"), second.copy(subject = "wet"),
            second.copy(operation = "latest"), second.copy(then = "compare"))) {
            var calls = 0
            val answer = session.run(first, { _, _, _ -> calls++; found.copy(metric = 2) }) { bad }
            assertFalse(answer.success)
            assertFalse(answer.text.contains("Robin"))
            assertEquals(1, calls)
        }
        val offline = Answer("Offline")
        assertNull(session.interpret("How many dirty diapers today?", null) { Route("log") })
        assertEquals(offline, session.run(first, { _, _, _ -> offline }) { error("Read failed") })
        assertEquals(offline, session.run(first, { tool, _, _ ->
            if (tool == first) found.copy(metric = 1) else offline
        }) { second })
    }

    @Test fun separateTopicsCanEachContributeOneAnswer() = runTest {
        val first = Lookup("count", "wet", "today", "and")
        val second = Lookup("count", "soiled", "today")
        val input = "How many wet and dirty diapers today?"
        val result = session.run((prediction(input, first) as Care.Read).lookup!!, { lookup, _, _ ->
            Answer(if (lookup == first) "3 wet." else "1 dirty.", true)
        }) { (prediction(input, second) as Care.Read).lookup }
        assertEquals("3 wet. 1 dirty.", result.text)
    }
}
