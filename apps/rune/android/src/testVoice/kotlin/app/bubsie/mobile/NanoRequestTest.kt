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
    private val answer = CareIntent("latest", "soiled", "", "all")
    private val json = """{"action":"latest","value":"soiled","period":"all","then":"done","child":""}"""
    private val session = HistorySession()

    @OptIn(ExperimentalGenAiApi::class)
    @Test fun bothMlKitRequestBuildersUseOnlyTheNormalizedTextAndTheCareSchemaIsRegistered() {
        val request = NanoRequest(Selection(selected).forNano(question)!!)
        val typed = request.typedContent()
        assertEquals(CareIntent::class, typed.outputClass)
        assertFalse("Avoid appending the full schema to the question", typed.includeSchemaInPrompt)
        val provider = ServiceLoader.load(GenerableProvider::class.java, CareIntent::class.java.classLoader)
            .single { it.targetClass == typed.outputClass }
        assertNotNull(provider.getGenerableDetail())
        for (content in listOf(typed.generateContentRequest, request.content())) {
            val part = content.contents.single().parts.single() as TextPart
            assertEquals(request.prompt(), part.textString)
            assertFalse(part.textString.contains("Robin"))
            assertFalse(part.textString.contains(json))
        }
    }

    @Test fun policyMessagesDistinguishTheSubmittedRequestFromTheGeneratedReply() {
        val request = GenAiException(Exception(), ErrorCode.REQUEST_PROCESSING_ERROR).guidance()
        val reply = GenAiException(Exception(), ErrorCode.RESPONSE_PROCESSING_ERROR).guidance()
        assertTrue(request.contains("blocked the request"))
        assertTrue(request.contains("ML Kit 4"))
        assertFalse(request.contains("reply"))
        assertTrue(reply.contains("blocked the reply"))
        assertTrue(reply.contains("ML Kit 11"))
    }

    @Test fun selectedNameStaysLocalAndOnlyTheDirtyDiaperToolCanAnswer() = runTest {
        val input = Selection(selected).forNano(question)!!
        assertEquals("when did the baby last poop", input)
        val care = session.interpret(input, null) { request ->
            assertTrue(request.readOnly)
            for (secret in listOf("Robin", "Alex", "Jo Lee", "nap1", "account-server-child")) {
                assertFalse(request.prompt().contains(secret))
            }
            assertNull(request.validate(answer.copy(value = "feed")))
            assertNull(request.validate(answer.copy(value = "wet")))
            assertNull(request.validate(answer.copy(period = "today")))
            assertNull(request.validate(CareIntent("diaper", "soiled", "")))
            assertEquals(lookup, (request.validate(answer) as Care.Read).lookup)
            request.validate(Care.decodeIntent(json))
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

    @Test fun residualNameIsNeverDiscardedByASecondAttempt() = runTest {
        val input = "When did someone else last poop?"
        for (prediction in listOf(answer.copy(child = "Jamie"), Care.decodeIntent(json.replace("\"child\":\"\"", "\"child\":\"Jamie\"")))) {
            var attempts = 0
            try {
                session.interpret(input, null) {
                    if (++attempts == 1) it.validate(prediction) else it.validate(answer)
                }
                fail("Expected an unverified name")
            } catch (_: UnverifiedChild) {
                assertEquals(1, attempts)
            }
        }
    }

    @Test fun formatAndSizeErrorsAllowOneShorterReadWithStrictJson() = runTest {
        val input = Selection(selected).forNano(question)!!
        for (code in listOf(ErrorCode.STRUCTURED_OUTPUT_REQUEST_ERROR, ErrorCode.STRUCTURED_OUTPUT_RESPONSE_ERROR,
            ErrorCode.STRUCTURED_OUTPUT_MAX_TOKENS_ERROR, ErrorCode.REQUEST_TOO_LARGE, ErrorCode.NOT_SUPPORTED)) {
            val attempts = mutableListOf<NanoRequest>()
            val result = session.interpret(input, null) { request ->
                attempts.add(request)
                if (attempts.size == 1) throw GenAiException(Exception(), code)
                assertTrue(request.plainJson && request.readOnly)
                assertFalse(request.prompt().contains("Robin"))
                assertTrue(request.prompt().length < attempts.first().prompt().length)
                assertNull(request.validate(Care.decodeIntent(json + json)))
                request.validate(Care.decodeIntent(json))
            }
            assertEquals(lookup, (result as Care.Read).lookup)
            assertEquals(2, attempts.size)
        }
    }

    @Test fun errorsPreserveOnlyTheCodeAndNeverRetryPolicyQuotaOrServiceFailures() = runTest {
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
                assertTrue(e.guidance().contains("ML Kit $code"))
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

    @Test fun anErrorCannotRepairIntoALogOrRetryAMissingValue() = runTest {
        val failure = GenAiException(Exception(), ErrorCode.STRUCTURED_OUTPUT_RESPONSE_ERROR)
        for (followUp in listOf(null, Care.parse("diaper", "") as Care.Missing)) {
            var attempts = 0
            try {
                session.interpret("wet diaper", followUp) {
                    if (++attempts == 1) throw failure
                    it.validate(CareIntent("diaper", "wet", ""))
                }
                fail("No write should be offered")
            } catch (e: GenAiException) {
                assertSame(failure, e)
                assertEquals(if (followUp == null) 2 else 1, attempts)
            }
        }
    }
}
