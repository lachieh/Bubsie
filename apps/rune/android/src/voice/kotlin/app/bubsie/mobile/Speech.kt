package app.bubsie.mobile

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import java.util.Locale

internal class Speech(private val context: Context) {
    private val main = Handler(Looper.getMainLooper())
    private var listener: SpeechRecognizer? = null
    private var timeout: Runnable? = null
    private var speaker: TextToSpeech? = null
    private var ready = false
    private var generation = 0

    val available get() = Build.VERSION.SDK_INT >= 31 &&
        SpeechRecognizer.isOnDeviceRecognitionAvailable(context)
    val listening get() = listener != null

    fun listen(result: (String?) -> Unit) {
        cancel()
        if (Build.VERSION.SDK_INT < 31 || !available) return result(null)
        val turn = generation
        fun finish(text: String?) {
            if (turn != generation) return
            cancel()
            result(text)
        }
        try {
            val recognizer = SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
            listener = recognizer
            recognizer.setRecognitionListener(object : RecognitionListener {
                override fun onResults(results: Bundle) {
                    finish(results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull())
                }
                override fun onError(error: Int) = finish(null)
                override fun onReadyForSpeech(params: Bundle?) {}
                override fun onBeginningOfSpeech() {}
                override fun onRmsChanged(rmsdB: Float) {}
                override fun onBufferReceived(buffer: ByteArray?) {}
                override fun onEndOfSpeech() {}
                override fun onPartialResults(partialResults: Bundle?) {}
                override fun onEvent(eventType: Int, params: Bundle?) {}
            })
            val locale = Locale.getDefault().takeIf { it.language == "en" } ?: Locale.US
            recognizer.startListening(Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                putExtra(RecognizerIntent.EXTRA_LANGUAGE, locale.toLanguageTag())
                putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
                putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
            })
            timeout = Runnable { finish(null) }.also { main.postDelayed(it, 25_000) }
        } catch (_: RuntimeException) {
            finish(null)
        }
    }

    fun stop() = listener?.stopListening()

    fun cancel() {
        generation++
        timeout?.let(main::removeCallbacks)
        timeout = null
        val previous = listener
        listener = null
        previous?.cancel()
        previous?.destroy()
        speaker?.stop()
    }

    fun enable(enabled: Boolean, onReady: (Boolean) -> Unit) {
        speaker?.shutdown()
        speaker = null
        ready = false
        if (!enabled) return
        lateinit var engine: TextToSpeech
        engine = TextToSpeech(context.applicationContext) { status ->
            main.post {
                if (speaker !== engine) return@post
                val voice = if (status == TextToSpeech.SUCCESS) engine.voices?.filter {
                    it.locale.language == "en" && !it.isNetworkConnectionRequired &&
                        TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features.orEmpty()
                }?.maxByOrNull { if (it.locale == Locale.getDefault()) 1 else 0 } else null
                ready = voice != null && engine.setVoice(voice) == TextToSpeech.SUCCESS
                onReady(ready)
            }
        }
        speaker = engine
    }

    fun speak(text: String) {
        if (ready && context.unlocked()) speaker?.speak(text, TextToSpeech.QUEUE_FLUSH, null, "care")
    }

    fun close() {
        cancel()
        speaker?.shutdown()
        speaker = null
        ready = false
    }
}
