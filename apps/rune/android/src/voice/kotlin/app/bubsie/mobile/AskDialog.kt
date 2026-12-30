package app.bubsie.mobile

import android.Manifest
import android.annotation.SuppressLint
import android.app.Dialog
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.mlkit.genai.common.GenAiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.roundToInt

@SuppressLint("SetTextI18n")
internal class AskDialog(
    val host: BubsieActivity,
    private val app: VoiceApplication,
    private val target: Selection,
    closed: () -> Unit,
) : Dialog(host) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val speech = Speech(host)
    private val nano = lazy { Nano() }
    private var operation: Job? = null
    private var busy = false
    private var saving = false
    private var requestingMic = false
    private var model: Nano.Status? = null
    private var change: Proposal? = null
    private var followUp: Care.Missing? = null
    private var captured = target
    private val dark = target.night || (host.resources.configuration.uiMode and
        Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES)
    private val colors = if (dark) WidgetCore.design.dark else WidgetCore.design.light
    private val font = Typeface.createFromAsset(host.assets, "fonts/PlusJakartaSans.ttf")
    private val body = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(dp(20), dp(18), dp(20), dp(12))
    }
    private val scroll = ScrollView(context).apply { addView(body) }
    private val title = label("Ask Bubsie", 30, colors.text).apply {
        typeface = Typeface.createFromAsset(host.assets, "fonts/InstrumentSerif-Regular.ttf")
    }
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
    private val retry = button("Check again") { checkModel(model == Nano.Status.DOWNLOADABLE) }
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
        setTitle("Ask Bubsie")
        window?.apply {
            addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            setBackgroundDrawable(rounded(colors.surface, 24))
        }
        body.addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(title, LinearLayout.LayoutParams(0, -2, 1f))
            addView(button("Close") { dismiss() })
        })
        body.addView(label("For ${target.baby}  ·  Recent logs", 15))
        answer.text = "Try “When was the last feed?” or “Log a 90 ml bottle.” Leave out names."
        body.addView(answer, spaced(14))
        body.addView(input, spaced(10))
        body.addView(pair(mic, send), spaced(6))
        body.addView(pair(cancel, confirm), spaced(4))
        body.addView(status, spaced(8))
        body.addView(retry)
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
        setContentView(scroll)
        setOnDismissListener {
            scope.cancel()
            speech.close()
            if (nano.isInitialized()) nano.value.close()
            input.text.clear()
            closed()
        }
        setOnShowListener {
            window?.setLayout(minOf(dp(440), host.resources.displayMetrics.widthPixels - dp(32)), -2)
            render()
            offer()
            checkModel(false)
        }
    }

    private fun dp(size: Int) = (size * host.resources.displayMetrics.density).roundToInt()
    private fun spaced(top: Int) = LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(top) }
    private fun rounded(fill: Int, radius: Int = 14) = GradientDrawable().apply {
        setColor(fill)
        cornerRadius = dp(radius).toFloat()
    }

    private fun label(message: String, size: Int = 14, color: Int = colors.muted) = TextView(context).apply {
        typeface = font
        textSize = size.toFloat()
        text = message
        setTextColor(color)
        setLineSpacing(dp(2).toFloat(), 1f)
    }

    private fun button(name: String, primary: Boolean = false, click: () -> Unit) = Button(context).apply {
        text = name
        isAllCaps = false
        typeface = font
        textSize = 15f
        minHeight = dp(48)
        setPadding(dp(10), 0, dp(10), 0)
        setTextColor(if (primary && !dark) colors.onPrimary else colors.text)
        background = rounded(if (primary && !dark) colors.primary else if (primary) colors.line else colors.raised)
        setOnClickListener { click() }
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
        val ready = idle && model == Nano.Status.READY
        input.isEnabled = idle
        send.available(ready)
        mic.text = if (listening) "Stop" else "Speak"
        mic.available(listening || (ready && speech.available))
        confirm.isVisible = change != null
        confirm.available(!busy)
        cancel.isVisible = !saving && (!idle || followUp != null)
        retry.isVisible = idle && model != Nano.Status.READY && model != null
        retry.text = if (model == Nano.Status.DOWNLOADABLE) "Download Gemini Nano" else "Check again"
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

    private fun checkModel(download: Boolean) {
        model = null
        status.text = if (download) "Downloading Gemini Nano…" else "Checking Gemini Nano…"
        render()
        scope.launch {
            try {
                if (download) nano.value.download { status.text = it }
                model = withTimeoutOrNull(15_000) { nano.value.status() } ?: Nano.Status.UNAVAILABLE
                status.text = when (model) {
                    Nano.Status.READY -> {
                        val name = nano.value.name?.let { " ($it)" }.orEmpty()
                        "Gemini Nano$name is ready on this phone." +
                            if (speech.available) "" else " Type a request. On-device speech is unavailable."
                    }
                    Nano.Status.DOWNLOADABLE -> "Gemini Nano needs a download from Google. Use Wi-Fi."
                    Nano.Status.DOWNLOADING -> "Android is downloading Gemini Nano."
                    else -> "Gemini Nano isn’t available. Check AICore and system updates."
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: GenAiException) {
                model = Nano.Status.UNAVAILABLE
                status.text = e.guidance()
            } catch (_: Exception) {
                model = Nano.Status.UNAVAILABLE
                status.text = "Couldn’t reach AICore. Check your network and system updates."
            }
            render()
        }
    }

    private fun start(block: suspend () -> Unit) {
        if (busy || !app.permitted(target)) return
        host.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(input.windowToken, 0)
        speech.cancel()
        busy = true
        render()
        operation = scope.launch {
            try {
                block()
            } catch (e: CancellationException) {
                throw e
            } catch (e: GenAiException) {
                message(e.guidance())
            } catch (_: Exception) {
                message(if (saving) "No confirmation. Check the log before retrying."
                    else "Couldn’t complete the request. Check your connection and try again.")
            } finally {
                saving = false
                busy = false
                render()
            }
        }
    }

    private fun reset() {
        if (saving) return
        operation?.cancel()
        speech.cancel()
        followUp = null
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
        if (model != Nano.Status.READY || busy || speech.listening || change != null) return
        val text = input.text.toString().trim()
        if (text.isBlank()) return message("Type a request or tap Speak.")
        if (text.length > 300) return message("Keep the request under 300 characters.")
        if (followUp == null && !fromSpeech) captured = app.selection ?: return
        start {
            message("Interpreting on this phone…")
            val request = withTimeoutOrNull(30_000) { nano.value.interpret(text, followUp) }
            if (!app.permitted(captured)) return@start dismiss()
            when (request) {
                null -> message("I couldn’t match one request. Try again without names, or use the log.")
                is Care.Missing -> {
                    followUp = request
                    input.text.clear()
                    message(request.prompt, true)
                }
                is Care.Read -> {
                    message("Refreshing care records…")
                    val reply = VoiceJournal.read(captured, request) { isShowing && app.permitted(captured) }
                    message(reply.text, reply.success)
                }
                is Care.Write -> review(Proposal(captured, request))
            }
        }
    }

    private fun review(proposal: Proposal) {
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
