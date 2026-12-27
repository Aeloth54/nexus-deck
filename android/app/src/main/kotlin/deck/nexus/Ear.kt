package deck.nexus

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import org.json.JSONObject

/**
 * Turns a spoken question into text, with the speech service of the phone (usually Google's). The
 * voice never goes to the PC: only the words do. `tell` gets what to pass to the page.
 */
class Ear(private val context: Context, private val tell: (JSONObject) -> Unit) {
    private var service: SpeechRecognizer? = null

    fun allowed() =
        context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    /** `language`: the one of the dashboard. */
    fun listen(language: String) {
        stop()
        if (!SpeechRecognizer.isRecognitionAvailable(context)) return fail("missing")
        // Of the phone, with its country, if it's the same.
        val own = context.applicationContext.resources.configuration.locales[0]
        val tongue = if (own.language == language) own.toLanguageTag() else language
        val ask = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, tongue)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        service = SpeechRecognizer.createSpeechRecognizer(context).also {
            it.setRecognitionListener(Heard(it))
            it.startListening(ask)
        }
    }

    /** No more to say: the words arrive in a moment. */
    fun enough() {
        service?.stopListening()
    }

    fun stop() {
        service?.destroy()
        service = null
    }

    fun fail(why: String) = tell(JSONObject().put("error", why))

    /** A service already stopped may still have something to say: it no longer counts. */
    private inner class Heard(private val mine: SpeechRecognizer) : RecognitionListener {
        private fun words(results: Bundle?) =
            results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()

        override fun onReadyForSpeech(params: Bundle?) {
            if (service === mine) tell(JSONObject().put("ready", true))
        }

        override fun onPartialResults(results: Bundle?) {
            val text = words(results)
            if (service === mine && text.isNotEmpty()) tell(JSONObject().put("text", text))
        }

        override fun onResults(results: Bundle?) {
            if (service !== mine) return
            stop()
            val text = words(results)
            if (text.isEmpty()) fail("nothing") else tell(JSONObject().put("text", text).put("done", true))
        }

        override fun onError(error: Int) {
            if (service !== mine) return
            stop()
            fail(
                when (error) {
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> "nothing"
                    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT,
                    SpeechRecognizer.ERROR_SERVER, SpeechRecognizer.ERROR_SERVER_DISCONNECTED -> "network"
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "permission"
                    SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED,
                    SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE -> "language"
                    else -> "other"
                },
            )
        }

        override fun onBeginningOfSpeech() = Unit
        override fun onRmsChanged(level: Float) = Unit
        override fun onBufferReceived(buffer: ByteArray?) = Unit
        override fun onEndOfSpeech() = Unit
        override fun onEvent(type: Int, params: Bundle?) = Unit
    }
}
