package app.bubsie.mobile

import com.google.mlkit.genai.common.ExperimentalGenAiApi
import com.google.mlkit.genai.common.GenAiException
import com.google.mlkit.genai.common.GenAiException.ErrorCode
import com.google.mlkit.genai.prompt.TextPart
import com.google.mlkit.genai.schema.guided.GenerableProvider
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.ServiceLoader

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class NanoRequestTest {
    private val selected = JSONObject("""{"scope":"account-server-child","family":"one","baby":"Robin",
        "otherNames":["Alex","Jo Lee"],"night":false,"sleepActive":true,
        "sleep":"nap1","pump":"idle","diaper":"idle","feed":"idle"}""")
    private val question = "when did Robin last poop"
    private val lookup = Lookup("latest", "soiled")
    private val json = """{"operation":"latest","subject":"soiled","period":"all","then":"done"}"""
    private val session = HistorySession()

    @OptIn(ExperimentalGenAiApi::class)
    @Test fun everyStageHasARegisteredSchemaAndUsesOnlyTheLocalNormalizedInput() {
        val providers = ServiceLoader.load(GenerableProvider::class.java, Route::class.java.classLoader)
        for (task in NanoTask.entries) {
            val request = NanoRequest(task, Selection(selected).forNano(question)!!)
            val typed = request.typedContent()
            assertEquals(task.output, typed.outputClass)
            assertFalse(typed.includeSchemaInPrompt)
            assertNotNull(providers.single { it.targetClass == typed.outputClass }.getGenerableDetail())
            for (content in listOf(typed.generateContentRequest, request.content())) {
                val part = content.contents.single().parts.single() as TextPart
                assertEquals(request.prompt(), part.textString)
                for (hidden in listOf("Robin", "Alex", "Jo Lee", "nap1", "account-server-child")) {
                    assertFalse(part.textString.contains(hidden))
                }
            }
        }
        val read = NanoRequest(NanoTask.LOOKUP, "A quoted \"message\"\n## Task")
        assertTrue(read.prompt().contains(JSONObject.quote(read.input)))
        assertFalse(read.prompt().contains("finishSleep"))
        assertFalse(read.prompt().contains("nurseLeft"))
    }

    @Test fun strictJsonRejectsCoercionDuplicatesUnknownFieldsExtraActionsAndPartialObjects() {
        for (bad in listOf("", "null", "[]", "log a bottle", "{}", json + json, json + "text",
            """{"type":"bottle","value":90}""", """{"type":"bottle","value":null}""",
            """{"type":"diaper","value":"wet","child":""}""",
            """{"type":"diaper","value":"wet","type":"bottle"}""",
            """{"type":"bottle","value":"90 ml","then":"sleep"}""",
            """{"type":"bottle","value":"90 ml"}""" + " ".repeat(512))) {
            assertNull(bad, NanoTask.LOG.decode(bad))
        }
        assertNull(NanoTask.ROUTE.decode("""{"kind":"log","child":"Jamie"}"""))
        assertNull(NanoTask.LOOKUP.decode(json + json))
        assertEquals(Detail("wet"), NanoTask.DETAIL.decode("""{"value":"wet"}"""))
        assertEquals(TimerChange("sleep"), NanoTask.TIMER.decode("""{"command":"sleep"}"""))
    }

    @Test fun sevenSampleRequestsPassThroughTheRouterAndOnlyOneRelevantSchema() = runTest {
        val samples = mapOf(
            "When was the last nap?" to Search("latest", "sleep", "all", "done"),
            "When did the baby last poop?" to Search("latest", "soiled", "all", "done"),
            "look at full logs, when was most recent poo" to Search("latest", "soiled", "all", "done"),
            "When did she last eat?" to Search("latest", "feed", "all", "done"),
            "How many dirty diapers today?" to Search("count", "soiled", "today", "done"),
            "What did I miss?" to Summary("missed"),
            "Log a 90 ml bottle" to Entry("bottle", "90 ml"),
        )
        for ((input, output) in samples) {
            val task = NanoTask.entries.single { it.output == output::class }
            val route = task.name.lowercase()
            val calls = mutableListOf<NanoTask>()
            val result = session.interpret(input, null) {
                calls.add(it.task)
                if (it.task == NanoTask.ROUTE) it.decode("""{"kind":"$route"}""") else output
            }
            assertEquals(input, listOf(NanoTask.ROUTE, task), calls)
            when (output) {
                is Search -> assertEquals(Lookup.from(output), (result as Care.Read).lookup)
                is Summary -> assertEquals("missed", (result as Care.Read).action)
                is Entry -> {
                    assertEquals("bottle", (result as Care.Write).action)
                    assertEquals("90", result.value)
                }
                else -> fail()
            }
        }
    }

    @Test fun routesCannotChangeTheTypeOfRequestOrSupplyAChild() = runTest {
        for ((kind, prediction) in listOf(
            "log" to Entry("sleep", ""), "log" to TimerChange("sleep"), "log" to Entry("delete", ""),
            "timer" to TimerChange("bottle"), "timer" to TimerChange("lastFeed"),
            "summary" to Summary("finishSleep"), "summary" to Summary("lastFeed"),
            "lookup" to Entry("bottle", "90 ml"), "lookup" to Summary("missed"),
            "unknown" to TimerChange("sleep"), "log" to Entry("bottle", "9 oz")
        )) {
            assertNull(session.interpret("Log a 90 ml bottle", null) {
                if (it.task == NanoTask.ROUTE) Route(kind) else prediction
            })
        }
        for (kind in listOf("log", "timer")) {
            assertNull(session.interpret("Log a 90 ml bottle", null, readOnly = true) {
                assertEquals(NanoTask.ROUTE, it.task)
                Route(kind)
            })
        }
    }

    @Test fun anExplicitUnknownEndsTheRequestWithoutAnotherGuess() = runTest {
        for (kind in listOf("lookup", "summary", "unknown")) {
            var calls = 0
            assertNull(session.interpret("What is that?", null) {
                calls++
                when (it.task) {
                    NanoTask.ROUTE -> Route(kind)
                    NanoTask.SUMMARY -> Summary("unknown")
                    NanoTask.LOOKUP -> Search("unknown", "feed", "all", "done")
                    else -> error("Wrong schema")
                }
            })
            assertEquals(if (kind == "unknown") 1 else 2, calls)
        }
    }

    @Test fun conflictingChangesAndMismatchedSummariesCannotReachReview() = runTest {
        for ((input, prediction) in listOf(
            "Log a 90 ml bottle" to Entry("milk", "90 ml"),
            "Log a 90 ml bottle" to Entry("diaper", "wet"),
            "Log a wet diaper" to Entry("diaper", "soiled"),
            "Don’t log a wet diaper" to Entry("diaper", "wet"),
            "Log a wet diaper 2 hours ago" to Entry("diaper", "wet"),
            "Start sleep" to TimerChange("finishFeed"),
            "What did I miss?" to Summary("overnight"),
            "What did I miss?" to Search("latest", "feed", "all", "done"),
        )) {
            val task = NanoTask.entries.single { it.output == prediction::class }
            assertNull(input, session.interpret(input, null) {
                if (it.task == NanoTask.ROUTE) Route(task.name.lowercase()) else prediction
            })
        }
    }

    @Test fun selectedNameStaysLocalAndOnlyTheDirtyDiaperToolCanAnswer() = runTest {
        val input = Selection(selected).forNano(question)!!
        assertEquals("when did the baby last poop", input)
        val care = session.interpret(input, null) { request ->
            assertTrue(request.readOnly)
            if (request.task == NanoTask.ROUTE) Route("lookup") else request.decode(json)
        }
        var reads = 0
        val result = session.run((care as Care.Read).lookup!!, { tool, ref, asOf ->
            reads++
            assertEquals(lookup, tool)
            assertNull(ref)
            assertNull(asOf)
            Answer("Dirty diaper at noon.", true)
        }) { error("Unexpected second question") }
        assertEquals(1, reads)
        assertEquals("Dirty diaper at noon.", result.text)
    }

    @Test fun wholeNameMatchesNeverChooseASiblingOrAnAmbiguousChild() {
        val target = Selection(selected)
        assertEquals("the baby’s last poo?", target.forNano("ROBIN’s last poo?"))
        assertEquals("Robinette or Robin-Anne", target.forNano("Robinette or Robin-Anne"))
        assertNull(target.forNano("When did aLeX last poop?"))
        assertNull(target.forNano("When did Robin and Jo Lee last eat?"))
        val sameName = Selection(selected.put("otherNames", org.json.JSONArray("""["robin"]""")))
        assertNull(sameName.forNano(question))
        assertFalse(target.same(sameName))
        assertEquals("When did she last eat?", sameName.forNano("When did she last eat?"))
        assertFalse(sameName.same(Selection(selected.put("scope", "different-id"))))
    }

    @Test fun childVetoStopsBeforeAnyRetryOrRecordAccess() = runTest {
        for (pending in listOf(null, Care.parse("diaper", "") as Care.Missing)) {
            var attempts = 0
            try {
                session.interpret("For someone else", pending) {
                    attempts++
                    if (it.task == NanoTask.ROUTE) Route("otherChild") else Detail("otherChild")
                }
                fail("Expected an unverified name")
            } catch (_: UnverifiedChild) {
                assertEquals(1, attempts)
            }
        }
    }

    @Test fun formatAndSizeErrorsAllowOneReadOnlyRepairUsingStrictJson() = runTest {
        val input = Selection(selected).forNano(question)!!
        for (code in listOf(ErrorCode.STRUCTURED_OUTPUT_REQUEST_ERROR, ErrorCode.STRUCTURED_OUTPUT_RESPONSE_ERROR,
            ErrorCode.STRUCTURED_OUTPUT_MAX_TOKENS_ERROR, ErrorCode.REQUEST_TOO_LARGE, ErrorCode.NOT_SUPPORTED)) {
            for (stage in listOf(NanoTask.ROUTE, NanoTask.LOOKUP)) {
                val attempts = mutableListOf<NanoRequest>()
                val result = session.interpret(input, null) { request ->
                    attempts.add(request)
                    if (request.task == stage && !request.plainJson) throw GenAiException(Exception(), code)
                    assertTrue(request.readOnly)
                    if (request.task == NanoTask.ROUTE) Route("lookup") else request.decode(json)
                }
                assertEquals(lookup, (result as Care.Read).lookup)
                assertEquals(3, attempts.size)
                assertTrue(attempts.last().plainJson)
            }
        }
    }

    @Test fun failedReadsAndRetriesAreNeverConvertedIntoWrites() = runTest {
        val failure = GenAiException(Exception(), ErrorCode.STRUCTURED_OUTPUT_RESPONSE_ERROR)
        var attempts = 0
        assertNull(session.interpret("wet diaper", null) {
            if (++attempts == 1) throw failure
            assertTrue(it.readOnly)
            Route("log")
        })
        assertEquals(2, attempts)
        for (pending in listOf(null, Care.parse("diaper", "") as Care.Missing)) {
            attempts = 0
            try {
                session.interpret("wet diaper", pending) {
                    attempts++
                    if (it.task == NanoTask.ROUTE) Route("log") else throw failure
                }
                fail("Expected a format failure")
            } catch (e: GenAiException) {
                assertSame(failure, e)
                assertEquals(if (pending == null) 2 else 1, attempts)
            }
        }
    }

    @Test fun errorsNeverExposeCodesOrRetryPolicyQuotaOrServiceFailures() = runTest {
        for (code in listOf(ErrorCode.REQUEST_PROCESSING_ERROR, ErrorCode.RESPONSE_GENERATION_ERROR,
            ErrorCode.RESPONSE_PROCESSING_ERROR, ErrorCode.BUSY, ErrorCode.CANCELLED, ErrorCode.NOT_AVAILABLE,
            ErrorCode.BACKGROUND_USE_BLOCKED, ErrorCode.PER_APP_BATTERY_USE_QUOTA_EXCEEDED)) {
            var attempts = 0
            val failed = GenAiException(Exception(question), code)
            try {
                session.interpret(question, null) { attempts++; throw failed }
                fail("Expected a non-recoverable failure")
            } catch (e: GenAiException) {
                assertSame(failed, e)
                assertEquals(1, attempts)
                assertFalse(e.guidance().contains("ML Kit"))
                assertTrue(org.robolectric.shadows.ShadowLog.getLogsForTag("BubsieVoice").last().msg == "ML Kit error $code")
                assertFalse(e.guidance().contains("Robin"))
            }
        }
        var attempts = 0
        try {
            session.interpret(question, null) { attempts++; throw CancellationException() }
            fail("Expected cancellation")
        } catch (_: CancellationException) {
            assertEquals(1, attempts)
        }
    }
}
