package app.bubsie.mobile

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.os.Build
import android.text.InputType
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import androidx.core.view.isVisible
import com.google.mlkit.genai.common.GenAiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull

@SuppressLint("SetTextI18n")
internal class AskDialog(
    val host: BubsieActivity,
    private val app: VoiceApplication,
    private val target: Selection,
    closed: () -> Unit,
) : VoiceDialog(host, target.night, "Ask Bubsie") {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val speech = Speech(host)
    private val history = HistorySession()
    private var operation: Job? = null
    private var busy = false
    private var saving = false
    private var requestingMic = false
    private var change: Proposal? = null
    private var followUp: Care.Missing? = null
    private var captured = target
    private val answer = label("", 17, colors.text).apply {
        accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        setPadding(dp(14), dp(12), dp(14), dp(12))
        background = rounded(colors.raised)
    }
    private val input = EditText(context).apply {
        hint = "Ask a question or log care"
        setHintTextColor(colors.muted)
        setTextColor(colors.text)
        textSize = 16f
        typeface = font
        setSingleLine()
        imeOptions = EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        isSaveEnabled = false
        setOnEditorActionListener { _, action, _ ->
            if (action == EditorInfo.IME_ACTION_SEND) { ask(); true } else false
        }
    }
    private val mic = button("Speak") { microphone() }
    private val send = button("Ask", true) { ask() }
    private val confirm = button("Confirm", true) { confirm() }.apply { filterTouchesWhenObscured = true }
    private val cancel = button("Cancel") { reset() }
    private val status = label("Checking Gemini Nano…")
    private val settings = button("Gemini Nano settings") {
        speech.cancel()
        history.clear()
        host.openNanoSettings()
    }
    private val quick = button("Check logs without Nano") {
        shortcuts.isVisible = !shortcuts.isVisible
    }
    private val shortcuts = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        isVisible = false
        addView(button("Last dirty diaper") { lookup(Lookup("latest", "soiled")) }, spaced(6))
        addView(button("Sleep today vs yesterday") {
            lookup(Lookup("duration", "sleep", "today", "compare"), Lookup("duration", "sleep", "yesterday"))
        }, spaced(6))
        addView(button("Last bottle to next sleep") {
            lookup(Lookup("latest", "bottle", then = "after"), Lookup("next", "sleep"))
        }, spaced(6))
    }
    private val spoken = option("Speak replies") { on ->
        speech.enable(on) { ready ->
            if (!ready) {
                spokenUnavailable()
            }
        }
    }
    private val connected = option("Allow AppFunctions until lock") { on -> connect(on) }
    private val finishSleep = button("Finish sleep") { test("finishSleep") }
    private val tests = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        addView(label("Test AppFunctions on this phone"))
        addView(pair(button("Last feed") { test("lastFeed") }, button("Wet diaper") { test("diaper") }), spaced(6))
        addView(finishSleep, spaced(6))
    }

    init {
        window?.apply {
            addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        }
        body.addView(label("For ${target.baby}", 15))
        answer.text = "Try “When was the last poo?” or “How much did she sleep today?” You can use the selected baby’s name in questions."
        body.addView(answer, spaced(14))
        body.addView(input, spaced(10))
        body.addView(pair(mic, send), spaced(6))
        body.addView(pair(cancel, confirm), spaced(4))
        body.addView(status, spaced(8))
        body.addView(settings, spaced(6))
        body.addView(quick, spaced(6))
        body.addView(shortcuts)
        body.addView(spoken)
        if (target.night) {
            spoken.text = "Night mode · replies are silent"
            spoken.isEnabled = false
        }
        if (Build.VERSION.SDK_INT >= 36) {
            connected.isChecked = app.connectedTo(target)
            body.addView(connected)
            body.addView(label("Permitted Android assistants can read ${target.baby}’s care summaries and suggest changes. Review every change here."))
            body.addView(tests, spaced(8))
        } else body.addView(label("AppFunctions needs Android 16 or later."))
        setOnDismissListener {
            scope.cancel()
            history.clear()
            speech.close()
            input.text.clear()
            closed()
        }
        setOnShowListener {
            render()
            offer()
            app.nano.observe(scope) { model ->
                status.text = when (model) {
                    is NanoState.Ready -> if (speech.available) "Gemini Nano is ready on this phone."
                        else "Type a request. On-device speech is unavailable."
                    else -> model.description(context)
                }
                render()
            }
        }
    }

    private fun option(name: String, click: (Boolean) -> Unit) = CheckBox(context).apply {
        text = name
        typeface = font
        setTextColor(colors.text)
        minHeight = dp(48)
        filterTouchesWhenObscured = true
        setOnClickListener { click(isChecked) }
    }

    private fun pair(left: View, right: View) = LinearLayout(context).apply {
        addView(left, LinearLayout.LayoutParams(0, -2, 1f))
        addView(right, LinearLayout.LayoutParams(0, -2, 1f).apply { marginStart = dp(8) })
    }

    private fun Button.available(value: Boolean) {
        isEnabled = value
        alpha = if (value) 1f else .5f
    }

    private fun render() {
        val listening = speech.listening
        val idle = !busy && !listening && !requestingMic && change == null
        val ready = idle && app.nano.current is NanoState.Ready
        input.isEnabled = ready
        send.available(ready)
        mic.text = if (listening) "Stop" else "Speak"
        mic.available(listening || (ready && speech.available))
        confirm.isVisible = change != null
        confirm.available(!busy)
        cancel.isVisible = !saving && (!idle || followUp != null)
        settings.isVisible = idle && followUp == null
        quick.isVisible = settings.isVisible
        if (!quick.isVisible) shortcuts.isVisible = false
        connected.isEnabled = idle
        tests.isVisible = connected.isChecked && idle
        finishSleep.isVisible = app.selection?.sleepActive == true
    }

    private fun message(text: String, speak: Boolean = false) {
        answer.text = text
        scroll.post { scroll.smoothScrollTo(0, 0) }
        if (speak && spoken.isChecked && !target.night && app.permitted(target)) speech.speak(text)
    }

    private fun spokenUnavailable() {
        spoken.isChecked = false
        message("Install an offline English text-to-speech voice to hear replies.")
    }

    private fun checkBaby() {
        followUp = null
        history.clear()
        message("Check the selected baby and ask again. Use only the name shown above, or leave out names.")
    }

    private fun start(block: suspend () -> Unit) {
        if (busy || !app.permitted(target)) return
        host.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(input.windowToken, 0)
        speech.cancel()
        busy = true
        render()
        operation = scope.launch {
            var showShortcuts = false
            try {
                block()
            } catch (_: TimeoutCancellationException) {
                showShortcuts = true
                message(NANO_TIMEOUT_MESSAGE)
            } catch (e: CancellationException) {
                throw e
            } catch (_: UnverifiedChild) {
                checkBaby()
            } catch (e: GenAiException) {
                showShortcuts = true
                message(e.guidance())
            } catch (_: Exception) {
                message(if (saving) "No confirmation. Check the log before retrying."
                    else "Couldn’t complete the request. Check your connection and try again.")
            } finally {
                saving = false
                busy = false
                if (showShortcuts) {
                    history.clear()
                    followUp = null
                    shortcuts.isVisible = true
                }
                render()
            }
        }
    }

    private fun reset() {
        if (saving) return
        operation?.cancel()
        speech.cancel()
        followUp = null
        history.clear()
        change = null
        input.text.clear()
        message("Cancelled.")
        render()
    }

    private fun microphone() {
        if (speech.listening) {
            speech.stop()
            message("Finishing transcription…")
            return
        }
        if (!app.permitted(target)) return
        if (host.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            requestingMic = true
            render()
            host.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), BubsieActivity.MICROPHONE)
            return
        }
        if (followUp == null) captured = app.selection ?: return
        input.text.clear()
        message("Listening…")
        speech.listen { text ->
            render()
            if (!app.permitted(target)) return@listen dismiss()
            if (text.isNullOrBlank() || text.length > 300) {
                message("Couldn’t transcribe that on this phone. Try a short request or type it.")
            } else {
                input.setText(text)
                ask(fromSpeech = true)
            }
        }
        render()
    }

    fun permission(granted: Boolean) {
        if (!requestingMic) return
        requestingMic = false
        render()
        if (granted) microphone() else message("Microphone access is off. You can still type.")
    }

    private fun ask(fromSpeech: Boolean = false) {
        if (app.nano.current !is NanoState.Ready || busy || speech.listening || change != null) return
        val text = input.text.toString().trim()
        if (text.isBlank()) return message("Type a request or tap Speak.")
        if (text.length > 300) return message("Keep the request under 300 characters.")
        if (followUp == null && !fromSpeech) captured = app.selection ?: return
        val prompt = captured.forNano(text) ?: return checkBaby()
        val named = prompt != text
        if (named && followUp != null) return checkBaby()
        start {
            message("Interpreting on this phone…")
            val request = withTimeout(NANO_TIMEOUT_MS) {
                history.interpret(prompt, followUp, readOnly = named || readOnlyQuestion(prompt)) { step ->
                    if (app.permitted(captured) && isShowing) app.nano.interpret(step)
                    else null
                }
            }
            if (!app.permitted(captured)) return@start dismiss()
            if (request !is Care.Read || request.lookup == null) history.clear()
            when (request) {
                null -> message(if (named) "I couldn’t verify that question. To log care, leave out names."
                    else "I couldn’t verify what you meant. Try rephrasing, or check the logs below.")
                is Care.Missing -> {
                    followUp = request
                    input.text.clear()
                    message(request.prompt, true)
                }
                is Care.Read -> {
                    if (request.lookup != null) {
                        return@start runLookup(request.lookup) { context ->
                            message("Checking the second part of your question…")
                            val next = withTimeout(NANO_TIMEOUT_MS) {
                                app.nano.interpret(NanoRequest(prompt, context = context, readOnly = true))
                            }
                            (next as? Care.Read)?.lookup
                        }
                    }
                    message("Refreshing care records…")
                    val reply = VoiceJournal.read(captured, request) { isShowing && app.permitted(captured) }
                    message(reply.text, reply.success)
                }
                is Care.Write -> review(Proposal(captured, request))
            }
        }
    }

    private fun lookup(first: Lookup, second: Lookup? = null) {
        captured = app.selection ?: return
        input.text.clear()
        start { runLookup(first) { second } }
    }

    private suspend fun runLookup(first: Lookup, next: suspend (String) -> Lookup?) {
        val active = { isShowing && app.permitted(captured) }
        val answer = history.run(first, { tool, anchor, asOf ->
            message("Checking ${tool.label}…")
            VoiceJournal.lookup(captured, tool, anchor, asOf, active)
        }) { context -> if (active()) next(context) else null }
        if (!active()) return dismiss()
        input.text.clear()
        message(answer.text, answer.success)
    }

    private fun review(proposal: Proposal) {
        history.clear()
        followUp = null
        if (!proposal.valid(app.selection)) return message("The log changed. Please ask again.")
        if (proposal.change.action == "finishSleep" && !proposal.target.sleepActive) {
            return message("There’s no active sleep to finish. Check the log for the last nap.")
        }
        change = proposal
        val source = if (proposal.connected) "AppFunctions request. " else ""
        message("$source${proposal.change.description} for ${target.baby} now?", !proposal.connected)
        render()
    }

    private fun confirm() {
        val proposal = change ?: return
        if (busy) return
        change = null
        if (!proposal.valid(app.selection) || (proposal.connected && !app.connectedTo(target))) {
            message("This request expired or the log changed. Ask again.")
            return render()
        }
        saving = true
        start {
            message("Checking access and saving…")
            val reply = VoiceJournal.confirm(proposal) {
                isShowing && app.permitted(target) && (!proposal.connected || app.connectedTo(target))
            }
            input.text.clear()
            message(reply.text, reply.success)
        }
    }

    fun offer() {
        if (busy || change != null || speech.listening || followUp != null) return
        app.takeProposal()?.let(::review)
    }

    private fun connect(on: Boolean) {
        connected.isChecked = false
        start {
            message("Updating Android AppFunctions…")
            connected.isChecked = app.setConnected(target, on)
            message(when {
                connected.isChecked -> "AppFunctions on. Try a question or review a change below."
                on -> "Android couldn’t enable these functions. Try again after indexing."
                else -> "AppFunctions off."
            })
        }
    }

    private fun test(action: String) {
        if (Build.VERSION.SDK_INT < 36 || !app.connectedTo(target)) return
        start {
            message("Checking Android’s AppFunctions index…")
            val text = withTimeoutOrNull(15_000) { ConnectedCare.test(host, action) }
                ?: "Android didn’t reply. Reopen Ask Bubsie to check for a request."
            if (!app.connectedTo(target)) return@start dismiss()
            val proposal = if (action != "lastFeed") app.takeProposal() else null
            if (proposal != null) review(proposal) else message(text)
        }
    }

    fun updated(selection: Selection?) {
        if (!target.same(selection) || target.night != selection?.night) {
            dismiss()
            return
        }
        finishSleep.isVisible = selection.sleepActive
    }

    fun pause(stopped: Boolean) {
        speech.cancel()
        if (stopped || !requestingMic) dismiss()
    }
}
