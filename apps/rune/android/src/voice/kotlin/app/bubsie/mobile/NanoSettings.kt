package app.bubsie.mobile

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.provider.Settings
import android.text.format.Formatter
import android.view.View
import android.widget.ProgressBar
import android.widget.Switch
import android.widget.Toast
import androidx.core.net.toUri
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

private const val AICORE = "com.google.android.aicore"

internal fun NanoState.description(context: Context): String = when (this) {
    NanoState.Off -> "Gemini Nano is off for Bubsie."
    NanoState.Checking -> "Checking Gemini Nano…"
    NanoState.Downloadable -> "Download the files Ask Bubsie needs. Use Wi-Fi for large downloads."
    is NanoState.Ready -> "Ready on this phone" + (name?.let { " · $it" } ?: "")
    is NanoState.Unavailable -> message
    is NanoState.Downloading -> {
        val done = Formatter.formatShortFileSize(context, bytes)
        when {
            percent != null && total != null ->
                "$percent% · $done of ${Formatter.formatShortFileSize(context, total)}"
            bytes > 0 -> "$done downloaded"
            else -> "Android is downloading Gemini Nano…"
        }
    }
}

@SuppressLint("SetTextI18n", "UseSwitchCompatOrMaterialCode")
internal class NanoSettings(
    private val host: Activity,
    private val model: NanoController,
    night: Boolean,
) : VoiceDialog(host, night, "Gemini Nano") {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var returning = false
    private val enabled = Switch(context).apply {
        text = "Use Gemini Nano in Bubsie"
        textSize = 16f
        typeface = font
        setTextColor(colors.text)
        minHeight = dp(52)
        switchPadding = dp(12)
        thumbTintList = ColorStateList(
            arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
            intArrayOf(colors.primary, colors.muted),
        )
        trackTintList = ColorStateList.valueOf(colors.line)
        isChecked = model.current != NanoState.Off
        setOnCheckedChangeListener { _, use -> model.enable(use) }
    }
    private val status = label("", 16, colors.text)
    private val progress = ProgressBar(context, null, android.R.attr.progressBarStyleHorizontal).apply {
        progressTintList = ColorStateList.valueOf(colors.primary)
        progressBackgroundTintList = ColorStateList.valueOf(colors.line)
        indeterminateTintList = progressTintList
        max = 100
        contentDescription = "Gemini Nano download"
    }
    private val retry = button("Check again", true) { model.check() }
    private val download = button("Download Gemini Nano", true) { model.check(download = true) }
    private var testJob: Job? = null
    private val test = button("Test Gemini Nano", true) { testModel() }
    private val result = label("").apply {
        accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }

    init {
        body.addView(enabled, spaced(12))
        body.addView(status, spaced(4))
        body.addView(progress, spaced(8))
        body.addView(retry, spaced(12))
        body.addView(download, spaced(12))
        body.addView(test, spaced(12))
        body.addView(result, spaced(6))
        body.addView(label("Shared storage", 18, colors.text), spaced(24))
        body.addView(label("Android AICore shares Gemini Nano across apps. Turning it off for Bubsie keeps the shared model on your phone."), spaced(6))
        val installed = try {
            host.packageManager.getApplicationInfo(AICORE, 0)
        } catch (_: PackageManager.NameNotFoundException) {
            null
        }
        if (installed != null) {
            // ML Kit can release a client, but only Android can remove shared assets.
            host.packageManager.getLaunchIntentForPackage(AICORE)?.let { intent ->
                body.addView(label("In AICore, look for Settings → Manage AI models."), spaced(12))
                body.addView(button("Open AICore") { open(intent) }, spaced(8))
            }
            val storage = installed.manageSpaceActivityName?.let { name ->
                Intent(Intent.ACTION_DEFAULT).setClassName(AICORE, name)
            }?.takeIf { intent ->
                val info = host.packageManager.resolveActivity(intent, 0)?.activityInfo
                info?.exported == true && info.permission == null
            }
            val hint = if (storage == null) "Check Storage & cache in Android for removal options."
                else "Check AICore’s storage controls for removal options."
            body.addView(label("$hint Clearing AICore data can affect other apps."), spaced(12))
            body.addView(button("Manage AICore storage") {
                open(storage ?: Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:$AICORE".toUri()))
            }, spaced(8))
        } else {
            body.addView(label("Android AICore storage controls aren’t available on this phone."), spaced(12))
        }
        render(model.current)
        setOnShowListener { model.observe(scope, ::render) }
    }

    private fun open(intent: Intent) {
        try {
            host.startActivity(intent)
            returning = true
        } catch (_: ActivityNotFoundException) {
            unavailable()
        } catch (_: SecurityException) {
            unavailable()
        }
    }

    private fun unavailable() {
        Toast.makeText(context, "Look for Android AICore in Settings → Apps.", Toast.LENGTH_LONG).show()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus && testJob?.isActive == true) {
            testJob?.cancel()
            result.text = "Test cancelled."
        }
        if (hasFocus && returning) {
            returning = false
            model.check()
        }
    }

    private fun testModel() {
        if (model.current !is NanoState.Ready || testJob?.isActive == true) return
        test.isEnabled = false
        result.text = "Asking “When did the baby last poop?” on this phone…"
        testJob = scope.launch {
            try {
                var retried = false
                val answer = withTimeout(NANO_TIMEOUT_MS) {
                    HistorySession().interpret("When did the baby last poop?", null) {
                        retried = it.plainJson
                        model.interpret(it)
                    }
                }
                result.text = if ((answer as? Care.Read)?.lookup != Lookup("latest", "soiled")) {
                    "Nano replied, but I couldn’t verify the dirty diaper lookup."
                } else if (retried) {
                    "Passed on the shorter request. Nano chose the last dirty diaper lookup."
                } else {
                    "Passed. Nano chose the last dirty diaper lookup."
                }
            } catch (_: TimeoutCancellationException) {
                result.text = NANO_TIMEOUT_MESSAGE
            } catch (e: CancellationException) {
                throw e
            } catch (e: GenAiException) {
                result.text = e.guidance()
            } catch (_: UnverifiedChild) {
                result.text = "Nano unexpectedly included a name in its reply."
            } catch (_: Exception) {
                result.text = "The on-device test couldn’t finish. Check Android and AICore updates."
            } finally {
                test.isEnabled = true
            }
        }
    }

    private fun render(state: NanoState) {
        val transfer = state as? NanoState.Downloading
        status.accessibilityLiveRegion = if (transfer == null) View.ACCESSIBILITY_LIVE_REGION_POLITE
            else View.ACCESSIBILITY_LIVE_REGION_NONE
        status.text = state.description(context)
        progress.isVisible = transfer != null
        val percent = transfer?.percent
        progress.isIndeterminate = percent == null
        if (percent != null) progress.progress = percent
        retry.isVisible = state is NanoState.Unavailable
        download.isVisible = state == NanoState.Downloadable
        test.isVisible = state is NanoState.Ready
        result.isVisible = test.isVisible
        if (!test.isVisible) testJob?.cancel()
        result.text = "Try a sample question without opening your logs."
    }

    override fun onStop() {
        scope.cancel()
        super.onStop()
    }
}
