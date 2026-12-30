package app.bubsie.mobile

import android.os.SystemClock
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CareTest {
    private val session = HistorySession()

    @Test fun oneKnownQuestionOrChangeOnly() {
        for (action in listOf("lastFeed", "lastSide", "diapers", "elapsed", "overnight", "missed")) {
            assertEquals(action, (Care.parse(action, "") as Care.Read).action)
            assertNull(Care.parse(action, "left"))
        }
        for (action in listOf("sleep", "finishSleep", "breast", "switch", "finishFeed", "pump", "finishPump")) {
            val value = if (action == "breast") "left" else ""
            assertEquals(action, (Care.parse(action, value) as Care.Write).action)
        }
        assertNull(Care.parse("delete", ""))
        assertNull(Care.parse("breast", "both"))
        assertNull(Care.parse("pump", "10"))
    }

    @Test fun missingInformationCanOnlyCompleteTheSameRequest() = runTest {
        for ((action, value) in mapOf("diaper" to "both", "breast" to "left", "bottle" to "90 ml", "milk" to "90 ml")) {
            val missing = Care.parse(action, "") as Care.Missing
            assertNull(session.interpret(value, missing) { TimerChange("sleep") })
            assertNull(session.interpret(value, missing) { Entry("milk", value) })
            assertNull(session.interpret(value, missing) { Detail("yellow") })
            val result = session.interpret(value, missing) {
                assertEquals(NanoTask.DETAIL, it.task)
                Detail(value)
            } as Care.Write
            assertEquals(action, result.action)
            assertEquals(value.removeSuffix(" ml"), result.value)
        }
    }

    @Test fun amountsRequireUnitsAndTheReviewShowsExactlyWhatWillBeSaved() {
        val bottle = Care.parse("bottle", "3.5 oz", "Log a 3.5 ounce bottle") as Care.Write
        assertEquals("104", bottle.value)
        assertTrue(bottle.description.contains("3.5 oz (104 ml)"))
        for (ml in listOf("1", "60", "2000")) {
            assertEquals(ml, (Care.parse("milk", "$ml ml") as Care.Write).value)
        }
        for (bad in listOf("-1 ml", "0 ml", "2001 ml", "0 oz", "2.5 ml", "90", "90 ml wet",
            "1e2 ml", "NaN oz", "999 oz", "1 drop", "60 or 90 ml", "2 fl oz")) {
            assertNull(bad, Care.parse("bottle", bad))
        }
    }

    @Test fun nanoCannotAddUnitsOrChangeAnExplicitQuantity() {
        fun bottle(input: String) = Care.parse("bottle", "3 oz", input)
        assertTrue(bottle("Log a 3 bottle") is Care.Missing)
        assertNull(bottle("Log a 3 ml bottle"))
        assertNull(bottle("Log a 4oz bottle"))
        assertNull(bottle("Log 3 or 4 ounces"))
        assertTrue(bottle("Record three ounces") is Care.Write)
        assertTrue(bottle("3oz") is Care.Write)
        assertTrue(bottle("Record ounces") is Care.Missing)
        assertTrue(bottle("Record four ounces") is Care.Missing)
        assertNull(bottle("Log 30oz"))
    }

    @Test fun proposalExpiresAndCannotFollowAnotherChildHouseholdAccountOrTimer() {
        val snapshot = JSONObject("""{"scope":"account-server-child","family":"one","baby":"Robin",
            "night":false,"sleepActive":true,"sleep":"nap1","pump":"idle","diaper":"idle","feed":"idle"}""")
        val original = Selection(snapshot)
        val finish = Care.parse("finishSleep", "") as Care.Write
        val proposal = Proposal(original, finish)
        assertTrue(proposal.valid(Selection(snapshot)))
        assertFalse(proposal.valid(null))
        assertFalse(Proposal(original, finish, expires = SystemClock.elapsedRealtime()).valid(original))
        for (field in listOf("scope", "family", "baby", "sleep")) {
            assertFalse(field, proposal.valid(Selection(JSONObject(snapshot.toString()).put(field, "other"))))
        }
    }
}
