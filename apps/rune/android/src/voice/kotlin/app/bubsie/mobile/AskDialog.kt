package app.bubsie.mobile

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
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
    val host: Activity,
    private val app: VoiceApplication,
    private val target: Selection,
    private val nano: NanoController,
    private val openSettings: () -> Unit,
    closed: () -> Unit,
) : VoiceDialog(host, target.night, "Ask Bubsie") {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val speech = Speech(host)
    private val canSpeak = speech.available
    private val history = HistorySession()
    private var operation: Job? = null
    private var busy = false
    private var saving = false
    private var requestingMic = false
    private var change: Proposal? = null
    private var followUp: Care.Missing? = null
    private var captured = target
    private enum class Page(val heading: String) {
        ASK("Ask Bubsie"), QUICK("Quick answers"), OPTIONS("Voice & access")
    }
    private var page = Page.ASK
    private val child = label("For ${target.baby}", 15)
    private val answer = label("", 18, colors.text).apply {
        accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        isSaveEnabled = false
    }
    private val input = EditText(context).apply {
        minHeight = dp(56)
        setPadding(dp(14), dp(10), dp(14), dp(10))
        background = rounded(colors.raised).apply { setStroke(dp(1), this@AskDialog.colors.line) }
        setOnFocusChangeListener { _, focused ->
            background = rounded(colors.raised).apply {
                val palette = this@AskDialog.colors
                setStroke(dp(if (focused) 2 else 1), if (focused) palette.muted else palette.line)
            }
        }
        setHintTextColor(colors.muted)
        setTextColor(colors.text)
        textSize = 16f
        typeface = font
        setSingleLine()
        imeOptions = EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        isSaveEnabled = false
        doAfterTextChanged { updateActions() }
        setOnEditorActionListener { _, action, _ ->
            if (action == EditorInfo.IME_ACTION_SEND) { ask(); true } else false
        }
    }
    private val mic = button("Speak", true) { microphone() }
    private val send = button("Ask", true) { ask() }
    private val confirm = button("Save", true) { confirm() }.apply { filterTouchesWhenObscured = true }
    private val cancel = button("Cancel") { reset() }
    private val actions = row(cancel, mic, send, confirm)
    private val setup = label("")
    private val configure = button("Set up Gemini Nano", true) { modelSettings() }
    private val navigation = row(
        button("Quick answers", quiet = true) { navigate(Page.QUICK) },
        button("Settings", quiet = true) { navigate(Page.OPTIONS) },
    )
    private val spoken: CheckBox = option("Speak replies") { on ->
        speech.enable(on) { ready ->
            if (!ready) {
                spokenUnavailable()
            }
        }
    }
    private val voiceHint = label(if (target.night) "Night mode keeps replies silent."
        else "Read answers aloud while Ask Bubsie is open.")
    private val connected = option("Allow connected apps") { on -> connect(on) }
    private val accessHint = label("Until you lock this phone, approved Android assistants can read ${target.baby}’s care summaries and suggest changes. Only you can save them here.")
    private val accessError = label("").apply {
        accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    private val options = column().apply {
        addView(spoken, spaced(0))
        spoken.isEnabled = !target.night
        addView(voiceHint)
        if (Build.VERSION.SDK_INT >= 36) {
            addView(connected, spaced(16))
            addView(accessHint)
            addView(accessError, spaced(8))
        }
        addView(button("Gemini Nano settings") { modelSettings() }, spaced(24))
    }
    private val finishSleep = button("Finish sleep") { connectedAction("finishSleep") }
    private val connectedActions = column().apply {
        addView(label("Via connected apps", 15))
        addView(button("Last feed") { connectedAction("lastFeed") }, spaced(8))
        addView(button("Log a wet diaper") { connectedAction("diaper") }, spaced(8))
        addView(finishSleep, spaced(8))
    }
    private val shortcuts = column().apply {
        addView(button("Last dirty diaper") { lookup(Lookup("latest", "soiled")) }, spaced(0))
        addView(button("Sleep today vs yesterday") {
            lookup(Lookup("duration", "sleep", "today", "compare"), Lookup("duration", "sleep", "yesterday"))
        }, spaced(8))
        addView(button("Time from last bottle to sleep") {
            lookup(Lookup("latest", "bottle", then = "after"), Lookup("next", "sleep"))
        }, spaced(8))
        addView(connectedActions, spaced(20))
    }

    init {
        window?.apply {
            addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        }
        body.addView(child)
        body.addView(options, spaced(12))
        body.addView(shortcuts, spaced(20))
        body.addView(answer, spaced(20))
        body.addView(setup, spaced(16))
        body.addView(configure, spaced(12))
        body.addView(input, spaced(20))
        body.addView(actions, spaced(12))
        body.addView(navigation, spaced(8))
        body.isFocusableInTouchMode = true
        render()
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
            nano.observe(scope) { render() }
        }
    }

    private fun column() = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }

    private fun option(name: String, click: (Boolean) -> Unit) = CheckBox(context).apply {
        text = name
        typeface = font
        textSize = 16f
        setTextColor(colors.text)
        buttonTintList = android.content.res.ColorStateList.valueOf(colors.text)
        minHeight = dp(48)
        filterTouchesWhenObscured = true
        isSaveEnabled = false
        setOnClickListener { click(isChecked) }
    }

    private fun row(vararg buttons: View) = LinearLayout(context).apply {
        val config = resources.configuration
        val stack = config.screenWidthDp / config.fontScale < 300
        orientation = if (stack) LinearLayout.VERTICAL else LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        for (button in buttons) {
            val params = if (stack) spaced(4) else LinearLayout.LayoutParams(0, -2, 1f)
            if (!stack) {
                params.marginStart = dp(3)
                params.marginEnd = dp(3)
            }
            addView(button, params)
        }
    }

    private fun navigate(destination: Page) {
        speech.cancel()
        hideKeyboard()
        page = destination
        render()
        scroll.scrollTo(0, 0)
        if (destination == Page.ASK) offer()
    }

    override fun cancel() {
        if (saving) return
        if (page != Page.ASK && !busy) navigate(Page.ASK) else super.cancel()
    }

    private fun modelSettings() {
        speech.cancel()
        history.clear()
        openSettings()
    }

    private fun hideKeyboard() {
        host.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(input.windowToken, 0)
        input.clearFocus()
    }

    private fun updateActions() {
        val typed = !input.text.isNullOrBlank()
        send.isVisible = input.isVisible && (typed || !canSpeak)
        mic.isVisible = speech.listening || (input.isVisible && !typed && canSpeak)
        send.isEnabled = typed
        send.alpha = if (typed) 1f else .55f
    }

    private fun render() {
        val asking = page == Page.ASK
        val listening = speech.listening
        val idle = !busy && !listening && !requestingMic && change == null
        val ready = nano.current is NanoState.Ready
        title.text = if (change != null) "Review change" else page.heading
        child.isVisible = change == null && page != Page.OPTIONS
        close.text = if (asking) "Close" else "Back"
        close.isVisible = !asking || (idle && followUp == null)
        options.isVisible = page == Page.OPTIONS
        connected.isEnabled = !busy
        connected.isChecked = app.connectedTo(target)
        accessError.isVisible = accessError.text.isNotEmpty()
        shortcuts.isVisible = page == Page.QUICK
        connectedActions.isVisible = connected.isChecked
        finishSleep.isVisible = app.selection?.sleepActive == true
        answer.isVisible = asking && answer.text.isNotEmpty()
        setup.isVisible = asking && idle && !ready && !answer.isVisible
        if (setup.isVisible) setup.text = nano.current.description(context)
        configure.isVisible = setup.isVisible && nano.current !is NanoState.Checking
        configure.text = if (nano.current == NanoState.Downloadable) "Set up Gemini Nano" else "Gemini Nano settings"
        input.isVisible = asking && idle && ready
        input.hint = if (followUp == null) "Ask or log care" else "Your answer"
        mic.text = if (listening) "Stop" else "Speak"
        confirm.isVisible = change != null && !busy
        cancel.isVisible = !saving && (!idle || followUp != null)
        actions.isVisible = asking && (input.isVisible || cancel.isVisible || confirm.isVisible)
        navigation.isVisible = asking && idle && followUp == null
        updateActions()
    }

    private fun message(text: String, speak: Boolean = false) {
        answer.text = text
        answer.isVisible = text.isNotEmpty()
        scroll.post { scroll.smoothScrollTo(0, 0) }
        if (speak && spoken.isChecked && !target.night && app.permitted(target)) speech.speak(text)
    }

    private fun spokenUnavailable() {
        spoken.isChecked = false
        voiceHint.text = "Install an offline English voice to hear replies."
    }

    private fun checkBaby() {
        followUp = null
        history.clear()
        message("Check the baby shown above and try again without a name.")
        render()
    }

    private fun start(block: suspend () -> Unit) {
        if (busy || !app.permitted(target)) return
        hideKeyboard()
        page = Page.ASK
        speech.cancel()
        busy = true
        render()
        operation = scope.launch {
            var clearTurn = false
            try {
                block()
            } catch (_: TimeoutCancellationException) {
                clearTurn = true
                message(NANO_TIMEOUT_MESSAGE)
            } catch (e: CancellationException) {
                throw e
            } catch (_: UnverifiedChild) {
                checkBaby()
            } catch (e: GenAiException) {
                clearTurn = true
                message(e.guidance())
            } catch (_: Exception) {
                message(if (saving) "No confirmation. Check the log before retrying."
                    else "Couldn’t complete the request. Check your connection and try again.")
            } finally {
                saving = false
                busy = false
                if (clearTurn) {
                    history.clear()
                    followUp = null
                }
                render()
            }
        }
    }

    private fun reset() {
        if (saving) return
        requestingMic = false
        operation?.cancel()
        speech.cancel()
        followUp = null
        history.clear()
        change = null
        input.text.clear()
        message("")
        render()
    }

    private fun microphone() {
        if (speech.listening) {
            speech.stop()
            message("Finishing transcription…")
            return
        }
        if (!app.permitted(target)) return
        hideKeyboard()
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
        if (nano.current !is NanoState.Ready || busy || speech.listening || change != null) return
        val text = input.text.toString().trim()
        if (text.isBlank()) return
        if (text.length > 300) return message("Keep the request under 300 characters.")
        if (followUp == null && !fromSpeech) captured = app.selection ?: return
        val prompt = captured.forNano(text) ?: return checkBaby()
        val named = prompt != text
        if (named && followUp != null) return checkBaby()
        start {
            message("Thinking…")
            val request = withTimeout(NANO_TIMEOUT_MS) {
                history.interpret(prompt, followUp, readOnly = named || readOnlyQuestion(prompt)) { step ->
                    if (app.permitted(captured) && isShowing) nano.generate(step)
                    else null
                }
            }
            if (!isShowing || !app.permitted(captured)) return@start dismiss()
            if (request !is Care.Read || request.lookup == null) history.clear()
            when (request) {
                null -> message(if (named) "I couldn’t verify that question. To log care, leave out names."
                    else "I couldn’t understand that. Try one short request.")
                is Care.Missing -> {
                    followUp = request
                    input.text.clear()
                    message(request.prompt, true)
                }
                is Care.Read -> {
                    if (request.lookup != null) {
                        return@start runLookup(request.lookup) { context ->
                            message("Checking the log…")
                            val next = withTimeout(NANO_TIMEOUT_MS) {
                                nano.generate(NanoRequest(NanoTask.LOOKUP, prompt, context))
                            }
                            history.lookup(prompt, next)
                        }
                    }
                    message("Checking the log…")
                    val reply = VoiceJournal.read(captured, request) { isShowing && app.permitted(captured) }
                    if (!isShowing || !app.permitted(captured)) return@start dismiss()
                    input.text.clear()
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
        hideKeyboard()
        change = proposal
        val source = if (proposal.connected) "A connected app suggests this change. " else ""
        message("$source${proposal.change.description} for ${target.baby} now?", !proposal.connected)
        render()
    }

    private fun confirm() {
        val proposal = change ?: return
        if (busy) return
        if (!app.permitted(target)) return dismiss()
        change = null
        if (!proposal.valid(app.selection) || (proposal.connected && !app.connectedTo(target))) {
            message("This request expired or the log changed. Ask again.")
            return render()
        }
        saving = true
        start {
            message("Saving…")
            val reply = VoiceJournal.confirm(proposal) {
                isShowing && app.permitted(target) && (!proposal.connected || app.connectedTo(target))
            }
            input.text.clear()
            message(reply.text, reply.success)
        }
    }

    fun offer() {
        if (busy || change != null || speech.listening || followUp != null || requestingMic || page != Page.ASK) return
        app.takeProposal()?.let(::review)
    }

    private fun connect(on: Boolean) {
        if (busy || !app.permitted(target)) return
        busy = true
        accessError.text = ""
        render()
        operation = scope.launch {
            try {
                if (!app.setConnected(target, on) && on) {
                    accessError.text = "Android couldn’t connect. Try again in a moment."
                }
            } finally {
                busy = false
                render()
            }
        }
    }

    private fun connectedAction(action: String) {
        if (Build.VERSION.SDK_INT < 36 || !app.connectedTo(target)) return
        start {
            message("Checking the log…")
            val text = withTimeoutOrNull(15_000) { ConnectedCare.invoke(host, action) }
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
