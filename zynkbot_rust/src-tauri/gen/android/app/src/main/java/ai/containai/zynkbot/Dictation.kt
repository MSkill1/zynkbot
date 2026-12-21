package ai.containai.zynkbot

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import java.io.File

/**
 * One dictation fed from the microphone stream (2026-10-20 rebuild). Replaces the
 * copies that each opened their own recorder: Vosk's SpeechService in the wake-word
 * service, in the assistant session and in the page's mic bridge, and
 * OpenAiDictation's recorder.
 *
 * Vosk: chunks go to a Recognizer; the live text (finished utterances plus the one in
 * progress) is reported on every change. Whisper: chunks go through the energy
 * endpointer, and since 2026-10-28 also to an [OpenAiRealtime] session, whose running
 * transcript is reported the same way as Vosk's; when speech ends the session's text
 * is the result, or the clip is uploaded as before if the stream failed or heard
 * nothing. Timers, hands-free only:
 * nothing said within 6 s → done; 2.3 s after the text stops changing → done; 30 s
 * cap. The app's mic button ends on [stop], and since 2026-11-15 by itself too, on
 * timers of its own sized for typing by voice (BUTTON_*): 60 s after the last new word,
 * 60 s with nothing said, 3 minutes at most (20 s and 30 s until 2026-12-07, when Matt
 * found a pause to think cut him off: "It seems to be like 30 seconds. Make it 60"). A mic left on while the user walked away
 * used to run until the tap and then take a long time to stop, with minutes of nothing
 * to transcribe or upload.
 *
 * Callbacks arrive on the main looper. [Listener.onFinal] gets the text ("" = nothing
 * heard) or null when the dictation was cancelled or failed.
 */
class Dictation(
    val engine: Engine,
    private val voskModel: org.vosk.Model?,
    private val apiKey: String?,
    private val timers: Boolean,
    private val listener: Listener,
    /** OpenAI only: stream the audio live ([OpenAiRealtime]) rather than upload on stop. */
    stream: Boolean = true,
) : MicStream.Sink {
    enum class Engine { VOSK, WHISPER }

    interface Listener {
        fun onPartial(text: String) {}
        fun onFinal(text: String?)
    }

    companion object {
        private const val TAG = "Dictation"
        const val SILENCE_MS = 2300L      // after the last change in the text (1.5 s until 2026-12-19: a pause to think ended the question)
        const val NO_SPEECH_MS = 6000L    // chime, then nothing: close, as Siri does
        const val CAP_MS = 30_000L        // ongoing speech cannot extend it (TV)
        const val BUTTON_SILENCE_MS = 60_000L     // mic button: after the last new word
        const val BUTTON_NO_SPEECH_MS = 60_000L   // mic button: nothing said at all
        const val BUTTON_CAP_MS = 180_000L        // mic button: regardless
        private const val RATE = MicStream.SAMPLE_RATE

        /** The Vosk model, loaded once per process and shared with the wake-word
         *  service's screen-off path. Null if it is not on the phone yet. */
        @Synchronized
        fun voskModel(context: Context): org.vosk.Model? {
            WakeWordService.sharedVoskModel?.let { return it }
            val dir = File(context.filesDir, "vosk-model")
            if (!dir.exists()) return null
            return try {
                org.vosk.Model(dir.absolutePath).also { WakeWordService.sharedVoskModel = it }
            } catch (e: Exception) {
                Log.w(TAG, "Vosk model load failed: ${e.message}"); null
            }
        }
    }

    private val main = Handler(Looper.getMainLooper())
    private val lock = Any()
    private var rec: org.vosk.Recognizer? = null
    private val committed = StringBuilder()
    private var lastPartial = ""
    private var samplesTotal = 0L
    private var samplesSinceChange = 0L
    private var sawSpeech = false
    private var chunks = 0
    private var partialsWithText = 0
    /** The live text last handed to the listener, and when it last changed (wall clock;
     *  -1 until any words arrive): what the mic button's timers watch, for both engines. */
    @Volatile private var lastEmitted = ""
    @Volatile private var textChangedAt = -1L
    // After "Hey Zynk" (timers), where the speech started and why listening ended go into the
    // file a problem report carries: on the Pixel that file is the only record that outlives
    // the turn, and without these lines a turn that came to nothing could not be told from
    // one the owner tapped away (2026-12-09). No words are in them. The level lines, one
    // every two seconds, stay in logcat.
    private val endpointer = if (engine == Engine.WHISPER) OpenAiDictation.Endpointer(timers) { line ->
        if (timers && !line.startsWith("level ")) WakeLog.i(TAG, line) else Log.i(TAG, line)
    } else null
    /** The live stream's own speech detector, for a turn the endpointer did not hear start
     *  (a voice across the room; see [OpenAiDictation.Endpointer.startNow]). Under [lock].
     *  Declared ahead of the session below, whose callbacks use it. */
    private val ear = OpenAiDictation.ServiceEar()
    /** The same, for reading outside the lock. */
    @Volatile private var startedByStream = false
    /** The live OpenAI session, connecting from the moment the dictation exists so the
     *  socket is usually up by the first word. Null for Vosk, without a key, or with
     *  DICTATION_STREAM=0; then the clip is uploaded on stop as before. */
    private val live: OpenAiRealtime? =
        if (engine == Engine.WHISPER && apiKey != null && stream) {
            try {
                OpenAiRealtime(apiKey, RATE, onSpeech = { started -> streamHeard(started) },
                    segmentSilenceMs = if (timers) OpenAiRealtime.TURN_SILENCE_MS else OpenAiRealtime.SEGMENT_SILENCE_MS) { text -> emit(text) }.also { it.open() }
            } catch (e: Exception) { Log.w(TAG, "Live stream not started: ${e.javaClass.simpleName}: ${e.message}"); null }
        } else null
    @Volatile private var done = false
    @Volatile var isCancelled = false
        private set
    val startedAt = System.currentTimeMillis()
    /** The stream owner's hook, run on the finishing thread before the listener hears
     *  anything, so the owner's state is right by the time the listener reacts. */
    @Volatile internal var onDone: (() -> Unit)? = null
    /** Samples still to drop before listening starts. The stream stays open through
     *  the chime, and its tail through the speaker and the room reached the endpointer
     *  as the start of speech (Pixel 2026-10-20 15:07, transcript "Beep!"). The owner
     *  sets this from how recently the chime ended. */
    @Volatile internal var skipSamples = 0L

    override fun onChunk(pcm: ShortArray, n: Int) {
        if (skipSamples > 0) { skipSamples -= n; return }
        val finished: String? = synchronized(lock) {
            if (done) return
            chunks++
            samplesTotal += n
            val byEngine = when (engine) {
                Engine.VOSK -> feedVosk(pcm, n)
                Engine.WHISPER -> {
                    // A stream that has died cannot say when the speech is over: the endpointer decides again.
                    if (startedByStream && live?.hasFailed == true) endpointer!!.endsOutside = false
                    val ended = endpointer!!.feed(pcm, n)
                    live?.feed(pcm, n)
                    if (ended) "speech ended" else if (ear.nothingSaid(elapsed())) "the service heard no words" else null
                }
            }
            byEngine ?: if (timers) null else buttonTimeout()
        }
        if (finished != null) finish(finished)
    }

    /** The live stream's own speech detector, on an OkHttp thread. A start the endpointer
     *  missed starts it on the stream's word, and then the stream also says when the speech
     *  is over ([OpenAiDictation.ServiceEar]: once it has words for it); a start the
     *  endpointer heard for itself changes nothing. */
    private fun streamHeard(started: Boolean) {
        var over = false
        synchronized(lock) {
            if (done) return
            val ep = endpointer ?: return
            if (started) {
                ear.speechStarted(ep.startNow())
                startedByStream = ear.started
            } else over = ear.speechStopped(elapsed())
        }
        if (over) finish("speech ended")
    }

    /** The mic button's timers (no hands-free timers): the reason to end, or null. With
     *  no live text possible (OpenAI without the stream) only the cap applies; a stream
     *  that never delivered a word counts as nothing said, and the clip still goes up. */
    private fun buttonTimeout(): String? {
        val ms = elapsed()
        // A live stream that has failed delivers no more words, so their absence says nothing
        // about whether the person is speaking: only the cap applies then, and the whole clip
        // goes up on stop (Matt, Pixel, 2026-12-05: a dictation ended by itself at 30 s,
        // "nothing said", while he was speaking, and the second half of the question was lost).
        val textBased = engine == Engine.VOSK || (live != null && !live.hasFailed)
        if (textBased) {
            val changed = textChangedAt
            if (changed < 0 && ms >= BUTTON_NO_SPEECH_MS) return "nothing said in ${BUTTON_NO_SPEECH_MS / 1000} s"
            if (changed >= 0 && System.currentTimeMillis() - changed >= BUTTON_SILENCE_MS) return "no new words for ${BUTTON_SILENCE_MS / 1000} s"
        }
        return if (ms >= BUTTON_CAP_MS) "listening cap, 3 minutes" else null
    }

    /** Under [lock]. Returns the reason the dictation is over, or null to carry on. */
    private fun feedVosk(pcm: ShortArray, n: Int): String? {
        val r = rec ?: try {
            val m = voskModel ?: return "no Vosk model"
            org.vosk.Recognizer(m, RATE.toFloat()).also { rec = it }
        } catch (e: Exception) { return "Vosk recognizer: ${e.message}" }
        var changed = false
        if (r.acceptWaveForm(pcm, n)) {
            val t = text(r.result, "text")
            if (t.isNotEmpty()) {
                if (committed.isNotEmpty()) committed.append(' ')
                committed.append(t)
                changed = true
                emit(committed.toString())
            }
            lastPartial = ""
        } else {
            val p = text(r.partialResult, "partial")
            if (p != lastPartial) {
                lastPartial = p
                if (p.isNotEmpty()) { changed = true; partialsWithText++; emit(join(committed.toString(), p)) }
            }
        }
        if (changed) { sawSpeech = true; samplesSinceChange = 0 } else samplesSinceChange += n
        if (!timers) return null
        val ms = samplesTotal * 1000 / RATE
        return when {
            !sawSpeech && ms >= NO_SPEECH_MS -> "no speech within ${NO_SPEECH_MS / 1000} s"
            sawSpeech && samplesSinceChange * 1000 / RATE >= SILENCE_MS -> "silence"
            ms >= CAP_MS -> "listening cap"
            else -> null
        }
    }

    /** The owner ends it: the mic button's second tap. The text so far is delivered. */
    fun stop() = finish("stopped")

    /** Abort: the listener gets onFinal(null). */
    fun cancel() {
        synchronized(lock) {
            if (done) return
            done = true; isCancelled = true
            closeVosk()
        }
        live?.abort()
        Log.i(TAG, "Dictation cancelled after ${elapsed()} ms")
        onDone?.invoke()
        main.post { listener.onFinal(null) }
    }

    private fun finish(reason: String) {
        val failed = reason.startsWith("no Vosk model") || reason.startsWith("Vosk recognizer")
        var full = ""
        var pcm = ByteArray(0)
        synchronized(lock) {
            if (done) return
            done = true
            when (engine) {
                Engine.VOSK -> {
                    val last = rec?.let { text(it.finalResult, "text") } ?: ""
                    closeVosk()
                    full = join(committed.toString(), last)
                }
                Engine.WHISPER -> pcm = endpointer!!.result()
            }
        }
        onDone?.invoke()
        if (failed) {
            if (timers) WakeLog.e(TAG, "Dictation failed: $reason") else Log.e(TAG, "Dictation failed: $reason")
            main.post { listener.onFinal(null) }
            return
        }
        when (engine) {
            Engine.VOSK -> {
                Log.i(TAG, "Vosk dictation ended ($reason) after ${elapsed()} ms: \"$full\" (chunks: $chunks, partials with text: $partialsWithText)")
                if (timers) WakeLog.i(TAG, "Vosk dictation ended ($reason) after ${elapsed()} ms: ${full.split(Regex("\\s+")).count { it.isNotBlank() }} words")
                main.post { listener.onFinal(full) }
            }
            Engine.WHISPER -> {
                val ended = "Whisper dictation ended ($reason) after ${elapsed()} ms: ${pcm.size / 1024} KB${if (live != null) ", live stream" else ""}${if (startedByStream) ", speech heard by the service first" else ""}${if (timers) ", longest pause inside ${endpointer?.longestPauseMs ?: 0} ms" else ""}"
                if (timers) WakeLog.i(TAG, ended) else Log.i(TAG, ended)
                if (pcm.isEmpty()) { live?.abort(); main.post { listener.onFinal("") }; return }
                val key = apiKey
                if (key == null) { live?.abort(); Log.w(TAG, "No OpenAI key"); main.post { listener.onFinal(null) }; return }
                Thread({
                    // The live session's text when it has any; otherwise (no stream, it
                    // failed, or it heard nothing) the upload-after-stop call as before.
                    val streamed = live?.finish()
                    val text = when {
                        !streamed.isNullOrEmpty() -> OpenAiDictation.guardSilence(streamed, pcm.size)
                        // Only the service heard speech, and it has no words for it: nothing was
                        // said. The clip does not go up for a second opinion, which on room noise
                        // comes back as made-up words.
                        startedByStream && live?.hasFailed != true -> { Log.i(TAG, "The service heard speech the phone did not, and gave no words for it: nothing said"); "" }
                        else -> OpenAiDictation.transcribe(key, OpenAiDictation.toWav(pcm))
                    }
                    main.post { if (!isCancelled) listener.onFinal(text) }
                }, "WhisperUpload").start()
            }
        }
    }

    private fun emit(live: String) {
        if (live != lastEmitted) {
            lastEmitted = live
            if (live.isNotBlank()) textChangedAt = System.currentTimeMillis()
        }
        main.post { listener.onPartial(live) }
        // A turn the service started is over once it has said the speech stopped and has
        // words for it. Only the OpenAI engine has such an ear, and its words arrive on an
        // OkHttp thread with no lock held.
        if (engine == Engine.WHISPER && live.isNotBlank()) {
            val over = synchronized(lock) { !done && ear.wordsArrived() }
            if (over) finish("speech ended")
        }
    }
    private fun closeVosk() { try { rec?.close() } catch (_: Exception) {}; rec = null }
    private fun elapsed() = System.currentTimeMillis() - startedAt
    private fun text(json: String?, field: String) =
        try { org.json.JSONObject(json ?: "").optString(field, "").trim() } catch (_: Exception) { "" }
    private fun join(a: String, b: String) = if (a.isEmpty()) b else if (b.isEmpty()) a else "$a $b"
}
