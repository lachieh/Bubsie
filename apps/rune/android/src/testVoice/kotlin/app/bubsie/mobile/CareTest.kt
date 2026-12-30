package app.bubsie.mobile

import android.os.SystemClock
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CareTest {
    private fun output(action: String, value: String = "", child: String = "") =
        """{"action":"$action","value":"$value","child":"$child"}"""

    @Test fun oneKnownQuestionOrChangeOnly() {
        for ((action, input) in mapOf(
            "lastFeed" to "When did she last eat?", "lastSide" to "Which side?",
            "diapers" to "How many diapers today?", "elapsed" to "Which timers are running?",
            "overnight" to "How was last night?", "missed" to "What did I miss?",
        )) {
            assertEquals(action, (Care.decode(output(action), input = input) as Care.Read).action)
            assertNull(Care.decode(output(action, "left")))
        }
        for (action in listOf("sleep", "finishSleep", "breast", "switch", "finishFeed", "pump", "finishPump")) {
            val value = if (action == "breast") "left" else ""
            assertEquals(action, (Care.decode(output(action, value)) as Care.Write).action)
        }
        for (bad in listOf(
            "", "null", "[]", output("delete"), output("lastFeed", child = "Other"),
            output("diaper", "wet", "Other"), output("breast", "both"), output("pump", "10"),
            output("finishSleep") + output("diaper", "wet"), "log a wet diaper",
            """{"action":"diaper","action":"sleep","child":"","value":""}""",
            """{"action":"bottle","value":90,"child":""}""",
            """{"action":"finishSleep","value":"","child":"","minutes":45}""",
            """{"action":"sleep","value":""}""", """{"action":"diaper","child":"","value":null}""",
        )) assertNull(bad, Care.decode(bad))
    }

    @Test fun missingInformationCanOnlyCompleteTheSameRequest() {
        val missing = Care.decode(output("diaper")) as Care.Missing
        assertNull(Care.decode(output("sleep"), missing))
        assertNull(Care.decode(output("diaper", "yellow"), missing))
        assertEquals("both", (Care.decode(output("diaper", "both"), missing) as Care.Write).value)
        assertTrue(Care.decode(output("breast")) is Care.Missing)
        assertTrue(Care.decode(output("bottle")) is Care.Missing)
        assertTrue(Care.decode(output("milk")) is Care.Missing)
    }

    @Test fun amountsRequireUnitsAndTheReviewShowsExactlyWhatWillBeSaved() {
        val bottle = Care.decode(output("bottle", "3.5 oz"), input = "Log a 3.5 ounce bottle") as Care.Write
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
        val bottle = CareIntent("bottle", "3 oz", "")
        assertTrue(Care.validate(bottle, null, "Log a 3 bottle") is Care.Missing)
        assertNull(Care.validate(bottle, null, "Log a 3 ml bottle"))
        assertNull(Care.validate(bottle, null, "Log a 4oz bottle"))
        assertNull(Care.validate(bottle, null, "Log 3 or 4 ounces"))
        assertNull(Care.validate(bottle.copy(child = "Sam"), null, "Log 3oz for Sam"))
        assertTrue(Care.validate(bottle, null, "Record three ounces") is Care.Write)
        val missing = Care.decode(output("bottle")) as Care.Missing
        assertTrue(Care.validate(bottle, missing, "3oz") is Care.Write)
        assertNull(Care.validate(bottle.copy(action = "milk"), missing, "3oz"))
        assertNull(Care.decode(output("bottle", "3 oz"), input = "Log 30oz"))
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
