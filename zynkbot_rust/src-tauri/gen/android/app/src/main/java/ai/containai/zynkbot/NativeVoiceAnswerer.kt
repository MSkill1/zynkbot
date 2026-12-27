package ai.containai.zynkbot

import android.content.Context
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Shared "answer a transcript entirely natively" logic: call ZynkCore.nativeSendMessage
 * and speak the reply with Android's built-in TextToSpeech. No Activity, no WebView, no
 * notification. Used by both WakeWordService (screen-off wake-word path) and
 * ZynkAssistantSession (the OS assistant-role entry point).
 *
 * Streams: tokens are spoken as soon as a sentence completes (QUEUE_ADD), so the user
 * hears the start of the answer while the rest is still generating — instead of a
 * silent 15-20s wait for the whole reply. Model-side markers (MEMORY_EXTRACT,
 * WEB_SEARCH_NEEDED) that the frontend strips are cut here too so they're never read
 * aloud. A failure is spoken, not swallowed.
 */
object NativeVoiceAnswerer {
    private const val TAG = "NativeVoiceAnswerer"
    private const val ERROR_LINE = "Zynkbot couldn't get an answer. Check the A I key in settings."
    private const val SEARCHING_LINE = "Let me check that."

    // The model's fixed reply when a hands-free transcript is not a request is NO_QUERY
    // (voice_prefs::HANDS_FREE_NOTE). It is handled as "nothing to say": no speech after the
    // "sent" tone, no chat turn, no history entry. The rule is in SpokenReply.

    @Volatile private var tts: TextToSpeech? = null

    /**
     * True from the start of answer() until the reply has finished playing. The page
     * mirrors it on the Stop button. The microphone is handled by WakeWordService's
     * state (a turn), not by this flag, since the 2026-10-20 rebuild.
     */
    @Volatile var speaking: Boolean = false
        private set

    /** Set by the user tapping Stop (via WakeWordBridge.stopSpeaking). Cuts the current
     *  utterance, drops everything queued, and makes the streaming speaker ignore any
     *  further tokens so the reply ends now rather than at the end of the paragraph. */
    @Volatile private var abortRequested: Boolean = false

    /** MainActivity registers this to push speaking state into the WebView so the
     *  app's Stop button lights up during native speech (it only knew about web TTS). */
    @Volatile var onSpeakingChanged: ((Boolean) -> Unit)? = null

    /** The owner of the turn went away while the answer was still being spoken (KI-195):
     *  the turn is then ended here, when the speech ends, and not by the owner. */
    private val turnLock = Any()
    private var ownerLeft = false

    /** Called by the owner of a turn (the assistant's window) when it closes. True: an
     *  answer is still being spoken, the turn stays open and this object ends it when the
     *  speech is over, so the listener for "Hey Zynk" does not open on the phone's own
     *  voice. False: nothing is being spoken, the owner ends the turn itself. */
    fun endTurnWhenSpoken(): Boolean = synchronized(turnLock) { if (speaking) { ownerLeft = true; true } else false }

    /** True while the engine is making the sound of an answer. Narrower than [speaking],
     *  which is also true while the model is still thinking. */
    fun soundNow(): Boolean = speaking && try { tts?.isSpeaking == true } catch (_: Exception) { false }

    private fun speechBegins() {
        synchronized(turnLock) { speaking = true; ownerLeft = false }
        try { onSpeakingChanged?.invoke(true) } catch (_: Exception) {}
    }

    /** [began]: this call opened the turn. The turn is also ended here when its owner left. */
    private fun speechEnds(began: Boolean) {
        val left = synchronized(turnLock) { speaking = false; val l = ownerLeft; ownerLeft = false; l }
        try { onSpeakingChanged?.invoke(false) } catch (_: Exception) {}
        if (began || left) try { WakeWordService.instance?.endTurn() } catch (_: Exception) {}
    }

    fun stopSpeaking() {
        abortRequested = true
        try { tts?.stop() } catch (_: Exception) {}
        currentSpeaker?.abort()
    }

    @Volatile private var currentSpeaker: SentenceSpeaker? = null

    /** One finished hands-free exchange, queued for the app's chat. `sources` is the
     *  reply's web_search_results object as JSON text, or "" when there was no search;
     *  the page attaches it to the answer so the search-sources drop-down appears
     *  exactly as it does for a typed search (2026-09-22). */
    data class Turn(val sessionId: String, val question: String, val answer: String, val at: Long, val preAnswer: String = "", val sources: String = "")

    private val pendingTurns = java.util.Collections.synchronizedList(mutableListOf<Turn>())

    /** MainActivity registers this to nudge the page (window.__nativeTurns) when an
     *  exchange completes; the page then drains via drainTurnsJson(). */
    @Volatile var onTurnCompleted: (() -> Unit)? = null

    /** Finished exchanges since the last drain, as a JSON array of
     *  {sessionId, question, answer, at}; cleared on return. */
    fun drainTurnsJson(): String {
        val arr = org.json.JSONArray()
        synchronized(pendingTurns) {
            for (t in pendingTurns) {
                val o = org.json.JSONObject()
                    .put("sessionId", t.sessionId).put("question", t.question)
                    .put("answer", t.answer).put("at", t.at).put("preAnswer", t.preAnswer)
                if (t.sources.isNotEmpty()) {
                    try { o.put("sources", org.json.JSONObject(t.sources)) } catch (_: Exception) {}
                }
                arr.put(o)
            }
            pendingTurns.clear()
        }
        return arr.toString()
    }

    /** Speak one line outside a model turn (a timer confirmation). Same microphone
     *  discipline as answer(): stop the wake-word loop first, re-arm afterwards.
     *  `raiseVolume` is false for a line nobody asked for just now (a timer going
     *  off): the ring that follows is on the alarm stream and is heard anyway. */
    fun say(context: Context, text: String, raiseVolume: Boolean = true) {
        abortRequested = false
        speechBegins()
        // Inside a turn already (a wake, the session): nothing to do. Outside one (a
        // page question answered by voice): open a turn so the detector does not hear
        // this, and close it after.
        val began = try { WakeWordService.instance?.beginTurn() ?: false } catch (_: Exception) { false }
        val volume = if (raiseVolume) volumeHold(context) else null
        try {
            val engine = engine(context) ?: return
            val speaker = SentenceSpeaker(engine, volume = volume)
            currentSpeaker = speaker
            speaker.speakNow(text)
            currentSpeaker = null
        } finally {
            volume?.release()
            speechEnds(began)
        }
    }

    /**
     * Text the way a speech engine should receive it: no markdown, symbols as words.
     * Otherwise "470 ÷ 20 = **23.5**" is read as "division sign ... equal asterisk
     * asterisk" (Pixel, 2026-09-06). Hands-free turns also tell the model its reply
     * will be spoken (android_jni::HANDS_FREE_NOTE); this is the safety net for
     * models that ignore that. The chat still receives the original markdown.
     */
    /** Drops the containment guard's banner ("⚠️ WARNING: … Proceeding with caution.")
     *  that Sovereign mode prepends to a flagged reply, up to its blank line. */
    fun stripGuardWarning(reply: String): String {
        val t = reply.trimStart()
        if (!(t.startsWith("⚠️") || t.startsWith("WARNING:") || t.startsWith("[WARN_ALLOW]"))) return reply
        val cut = t.indexOf("\n\n")
        return if (cut < 0) "" else t.substring(cut + 2).trimStart()
    }

    fun cleanForSpeech(raw: String): String {
        var t = raw
        t = t.replace(Regex("```[\\s\\S]*?```"), " ")
        t = t.replace(Regex("`([^`]*)`"), "\$1")
        t = t.replace(Regex("\\[([^\\]]+)\\]\\([^)]*\\)"), "\$1")
        t = SpeechText.withoutAddresses(t)   // a web address is said as the site's name (KI-195)
        t = t.replace(Regex("(?m)^\\s{0,3}#{1,6}\\s+"), "")
        t = t.replace(Regex("(?m)^\\s*(?:[-*•]|\\d+[.)])\\s+"), "")
        t = t.replace(Regex("(\\*\\*|__)(.+?)\\1"), "\$2")
        t = t.replace(Regex("(?<![\\w*])[*_](?=\\S)(.+?)(?<=\\S)[*_](?![\\w*])"), "\$1")
        t = t.replace("×", " times ").replace("÷", " divided by ").replace("−", " minus ")
            .replace("±", " plus or minus ").replace("≈", " approximately ")
            .replace("≠", " is not equal to ").replace("≤", " is at most ")
            .replace("≥", " is at least ").replace("→", " to ")
        t = t.replace(Regex("(?<=\\d)\\s*=\\s*(?=[\\d-])"), " equals ")
        t = t.replace(Regex("(?<=\\d)\\s*\\*\\s*(?=\\d)"), " times ")
        t = t.replace(Regex("(?<=\\d)\\s*/\\s*(?=\\d)"), " divided by ")
        t = t.replace(Regex("[*_#>|~]+"), " ")
        return t.replace(Regex("[ \\t]{2,}"), " ").trim()
    }

    /** Blocking: run on a background thread, never the main thread. Returns true if a
     *  reply was produced and spoken. On failure it speaks a short error line and
     *  returns false so the caller can also fall back to another delivery path. */
    fun answer(context: Context, transcript: String): Boolean {
        if (transcript.isBlank()) return false
        abortRequested = false
        speechBegins()
        // A wake or the assistant session has the turn open already; then this is a
        // no-op and the owner ends the turn. Otherwise this reply is its own turn.
        val began = try { WakeWordService.instance?.beginTurn() ?: false } catch (_: Exception) { false }
        val volume = volumeHold(context)
        try {
            return answerInner(context, transcript, volume)
        } finally {
            volume?.release()
            speechEnds(began)
        }
    }

    /** The reply's hold on the media volume (ReplyVolume), or null when the Voice
     *  settings switch is off. Nothing changes until the speaker's first sentence. */
    private fun volumeHold(context: Context): ReplyVolume.Hold? =
        try {
            if (MainActivity.raiseReplyVolume(context)) ReplyVolume.Hold(context)
            else { WakeLog.i(TAG, "Media volume not raised: the switch on the Voice page is off"); null }
        } catch (e: Exception) { WakeLog.w(TAG, "Media volume not raised: ${e.javaClass.simpleName}: ${e.message}"); null }

    private fun answerInner(context: Context, transcript: String, volume: ReplyVolume.Hold?): Boolean {
        val engine = engine(context) ?: return false
        val speaker = SentenceSpeaker(engine, leadInMs(context), volume)
        currentSpeaker = speaker
        val outputBefore = outputState(context)
        var failure: String? = null
        var sessionId = ""
        var noQuery = false
        ZynkCore.ensureInit(context)
        try {
            ZynkCore.nativeSendMessage(
                transcript, "", "", "", "sovereign", // default mode, 2026-09-20 — see App.jsx
                object : ZynkCore.Callback {
                    override fun onToken(token: String) { speaker.feed(token) }
                    override fun onEvent(name: String, payloadJson: String) {
                        if (name == "web-search") {
                            // The model's first answer ("I don't have that stored…") is being
                            // replaced by a searched one: stop voicing it and start fresh.
                            speaker.reset()
                            // The search plus a second model call can take a minute or more,
                            // and until now that whole stretch was silent after the "sent"
                            // chime. Mike (2026-09-20) gave up waiting and asked again before
                            // the first answer had finished. A short spoken cue here buys
                            // back that time without changing anything about the search itself.
                            // A brief pause first: stopping the engine and immediately asking it
                            // to speak again raced silently in the field 2026-09-21 (timing in
                            // the log matched how long the line takes to say, but nothing was
                            // heard) — a short gap for the engine to settle after stop() is a
                            // known workaround for Android's TextToSpeech doing this.
                            try { Thread.sleep(150) } catch (_: InterruptedException) {}
                            Log.i(TAG, "Speaking search filler: \"$SEARCHING_LINE\"")
                            speaker.speakNow(SEARCHING_LINE)
                            Log.i(TAG, "Search filler call returned (spokeAnything=${speaker.spokeAnything()})")
                            return
                        }
                        // What the app itself adds after a kit's lines ("Logged 2 eggs, 155
                        // calories. Today so far ..."): the spoken part ends at the first
                        // line, so until 2026-12-06 this was shown and never said.
                        if (name == "reply-note") {
                            val text = try { org.json.JSONObject(payloadJson).optString("text", "") } catch (_: Exception) { "" }
                            if (text.isNotBlank()) speaker.note(text)
                            return
                        }
                        if (name == "voice-session") {
                            sessionId = try { org.json.JSONObject(payloadJson).optString("session_id", "") } catch (_: Exception) { "" }
                        }
                    }
                    override fun onDone(replyJson: String) {
                        val parsed = try { org.json.JSONObject(replyJson) } catch (e: Exception) {
                            Log.w(TAG, "Could not parse native reply: ${e.message}"); null
                        }
                        // The containment guard's warning banner is for the screen, never
                        // for speech; the reply is what follows it.
                        val replyText = stripGuardWarning(parsed?.optString("reply_text", "") ?: "")
                        // What the model said before an automatic web search; shown as its
                        // own message above the searched answer (2026-09-20).
                        val preAnswer = parsed?.optString("pre_search_reply", "") ?: ""
                        val sources = parsed?.optJSONObject("web_search_results")?.toString() ?: ""
                        Log.i(TAG, "Native reply: \"${replyText.take(80)}\"")
                        if (SpokenReply.isVerdict(replyText)) {
                            Log.i(TAG, "Model judged the transcript not a request — staying silent")
                            noQuery = true
                            WakeWordService.reportOutcome(false)
                            speaker.discard()
                        } else if (replyText.isNotBlank()) {
                            // Queue the exchange for the app's chat now, not after speech:
                            // if the app is open it shows the answer while it is being read.
                            pendingTurns.add(Turn(sessionId, transcript, replyText, System.currentTimeMillis(), preAnswer, sources))
                            try { onTurnCompleted?.invoke() } catch (_: Exception) {}
                        }
                        // Not reported as a real interaction: a fluent TV line the model
                        // chose to answer ("Lindsey Clancy", 2026-09-08) would otherwise
                        // reset the back-off. Only clock commands do (ZynkAssistantSession.answerAndFinish).
                        // The verdict is never handed over: until 2026-12-09 finish() took the
                        // dropped reply back and the phone said "no query" (KI-166).
                        speaker.finish(if (noQuery) "" else replyText)
                        // The record of what was said, in the file a problem report carries. No
                        // words in it. It is written for the "not for me" verdict too, where
                        // nothing is handed to the engine at all.
                        val what = if (noQuery) "After the verdict that the words were not for it" else "Spoken answer"
                        WakeLog.i(TAG, "$what: ${speaker.record.summary()}. Sound before: $outputBefore. Sound after: ${outputState(context)}.")
                        if (!noQuery && replyText.isNotBlank() && speaker.record.silent()) {
                            WakeLog.w(TAG, "An answer was shown and the speech engine made no sound for it")
                        }
                        // The clip's label is decided here and nowhere else: a spoken answer
                        // is a real wake; NO_QUERY stays false (labelled above). Until
                        // 2026-10-20 the callers labelled the clip real whenever this
                        // function returned "handled", which NO_QUERY also does, so every
                        // TV line the model dismissed trained the verifier as the owner's
                        // voice (26 of 74 wakes on the Pixel that day).
                        if (!noQuery && speaker.spokeAnything()) WakeWordService.labelClip(true)
                    }
                    override fun onError(message: String) { failure = message }
                },
            )
        } catch (e: Throwable) {
            failure = e.message ?: "native path unavailable"
        }
        currentSpeaker = null
        if (failure != null) {
            Log.w(TAG, "Native reply failed: $failure")
            speaker.speakNow(ERROR_LINE)
            return false
        }
        if (noQuery) return true   // handled: nothing to say, and nothing to fall back to
        return speaker.spokeAnything()
    }

    /** The closing chime WakeWordService plays — used both as "your question was sent"
     *  and as "nothing heard, closing" so a false trigger that captured only the air
     *  conditioner still gives audible feedback instead of vanishing silently.
     *  Blocking (<=2s). */
    fun playCloseTone(context: Context) {
        try {
            val mp = MediaPlayer()
            mp.setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA) // media volume, see WakeWordService
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
            )
            context.resources.openRawResourceFd(R.raw.wake_chime_close)?.let { afd ->
                mp.setDataSource(afd.fileDescriptor, afd.startOffset, afd.length); afd.close()
            }
            mp.prepare()
            val latch = CountDownLatch(1)
            mp.setOnCompletionListener { it.release(); latch.countDown() }
            mp.start()
            latch.await(2000, TimeUnit.MILLISECONDS)
        } catch (e: Exception) {
            Log.w(TAG, "Sent tone failed: ${e.message}")
        }
    }

    fun shutdown() {
        try { tts?.shutdown() } catch (_: Exception) {}
        tts = null
    }

    // ── internals ────────────────────────────────────────────────────────────

    /** One TTS engine per process, created lazily; null if it can't initialise. */
    private fun engine(context: Context): TextToSpeech? {
        tts?.let { return it }
        val initLatch = CountDownLatch(1)
        var initOk = false
        val engine = TextToSpeech(context.applicationContext) { status ->
            initOk = status == TextToSpeech.SUCCESS; initLatch.countDown()
        }
        initLatch.await(5000, TimeUnit.MILLISECONDS)
        if (!initOk) { Log.w(TAG, "TTS init failed"); return null }
        engine.language = Locale.US
        pickBestVoice(engine)
        warmUp(engine)
        tts = engine
        return engine
    }

    /** The first utterance after the engine connects is reported as played but nothing
     *  reaches the speaker (GrapheneOS TTS on the Pixel, 2026-09-12: the spoken error
     *  line was "done" in 4.4 s and inaudible; the same line 30 s later was heard word
     *  for word). A short silent utterance takes that hit instead of the user's line. */
    private fun warmUp(engine: TextToSpeech) {
        val done = CountDownLatch(1)
        engine.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) {}
            override fun onDone(utteranceId: String?) { done.countDown() }
            @Deprecated("required override") override fun onError(utteranceId: String?) { done.countDown() }
            override fun onError(utteranceId: String?, errorCode: Int) { done.countDown() }
        })
        if (engine.playSilentUtterance(150, TextToSpeech.QUEUE_FLUSH, "zynk-warmup") == TextToSpeech.SUCCESS) {
            done.await(2000, TimeUnit.MILLISECONDS)
        }
        Log.i(TAG, "TTS warmed up")
    }

    /** The engine's default en-US voice is whatever it falls back to when its good voice
     *  data isn't installed — on the OnePlus an old, wavering synthetic voice. Prefer the
     *  highest-quality installed English voice; offline over network on a tie. */
    private fun pickBestVoice(engine: TextToSpeech) {
        try {
            val voices = engine.voices ?: return
            val english = voices.filter {
                it.locale?.language == "en" && !it.features.contains(TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED)
            }
            Log.i(TAG, "TTS voices (en): " + english.joinToString { "${it.name}/q${it.quality}${if (it.isNetworkConnectionRequired) "/net" else ""}" })
            val best = english.sortedWith(
                compareByDescending<android.speech.tts.Voice> { it.quality }
                    .thenByDescending { if (it.isNetworkConnectionRequired) 0 else 1 }
                    .thenByDescending { if (it.locale == Locale.US) 1 else 0 }
                    .thenBy { it.latency }
            ).firstOrNull() ?: return
            engine.voice = best
            Log.i(TAG, "TTS voice chosen: ${best.name} (quality=${best.quality}, network=${best.isNetworkConnectionRequired})")
        } catch (e: Exception) {
            Log.w(TAG, "Voice pick failed: ${e.message}")
        }
    }

    /**
     * Feeds streamed tokens, speaking each completed sentence immediately and queuing
     * the next behind it. finish() speaks any remainder (or the whole reply if nothing
     * ever streamed, e.g. a non-streaming backend) and blocks until playback ends.
     */
    /** A Bluetooth speaker or car that has gone quiet swallows the start of the next sound
     *  while its link wakes: "Logged your lunch" was heard as "of your lunch" on the Pixel
     *  playing through one (Matt, 2026-12-06; the text of the reply was whole). A short
     *  silence ahead of the first sentence takes that loss instead. Not confirmed on his
     *  speaker yet. */
    private fun leadInMs(context: Context): Long = try {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as android.media.AudioManager
        val bluetooth = am.getDevices(android.media.AudioManager.GET_DEVICES_OUTPUTS).any {
            it.type == android.media.AudioDeviceInfo.TYPE_BLUETOOTH_A2DP || it.type == android.media.AudioDeviceInfo.TYPE_BLE_HEADSET ||
                it.type == android.media.AudioDeviceInfo.TYPE_BLE_SPEAKER || it.type == android.media.AudioDeviceInfo.TYPE_HEARING_AID
        }
        if (bluetooth) 400L else 0L
    } catch (_: Exception) { 0L }

    /** What the sound has to pass through on its way out: the media volume the speech plays
     *  at, where the phone is sending media sound, and whether something else is playing.
     *  Logged with every spoken answer since an answer was shown and not heard twice on the
     *  Pixel (2026-12-09, KI-163), with nothing on record to say why. */
    internal fun outputState(context: Context): String = try {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as android.media.AudioManager
        val stream = android.media.AudioManager.STREAM_MUSIC
        val media = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
        val to = (if (android.os.Build.VERSION.SDK_INT >= 33) am.getAudioDevicesForAttributes(media) else am.getDevices(android.media.AudioManager.GET_DEVICES_OUTPUTS).toList())
            .map { outputName(it.type) }.distinct().joinToString(" and ").ifEmpty { "nowhere" }
        val mode = when (am.mode) {
            android.media.AudioManager.MODE_NORMAL -> "normal"
            android.media.AudioManager.MODE_RINGTONE -> "ringing"
            android.media.AudioManager.MODE_IN_CALL -> "in a call"
            android.media.AudioManager.MODE_IN_COMMUNICATION -> "in a voice call or chat"
            else -> "mode ${am.mode}"
        }
        "media volume ${am.getStreamVolume(stream)} of ${am.getStreamMaxVolume(stream)}${if (am.isStreamMute(stream)) " (muted)" else ""}, going to $to, " +
            "audio $mode${if (am.isMusicActive) ", other sound playing" else ""}"
    } catch (e: Exception) { "not known (${e.javaClass.simpleName})" }

    private fun outputName(type: Int): String = when (type) {
        android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER_SAFE -> "the phone's speaker"
        android.media.AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "the earpiece"
        android.media.AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, android.media.AudioDeviceInfo.TYPE_BLE_HEADSET, android.media.AudioDeviceInfo.TYPE_BLE_SPEAKER,
        android.media.AudioDeviceInfo.TYPE_BLE_BROADCAST -> "Bluetooth"
        android.media.AudioDeviceInfo.TYPE_BLUETOOTH_SCO -> "Bluetooth call audio"
        android.media.AudioDeviceInfo.TYPE_WIRED_HEADPHONES, android.media.AudioDeviceInfo.TYPE_WIRED_HEADSET -> "wired headphones"
        android.media.AudioDeviceInfo.TYPE_USB_HEADSET, android.media.AudioDeviceInfo.TYPE_USB_DEVICE, android.media.AudioDeviceInfo.TYPE_USB_ACCESSORY -> "USB audio"
        android.media.AudioDeviceInfo.TYPE_HEARING_AID -> "a hearing aid"
        android.media.AudioDeviceInfo.TYPE_HDMI, android.media.AudioDeviceInfo.TYPE_HDMI_ARC, android.media.AudioDeviceInfo.TYPE_HDMI_EARC -> "HDMI"
        android.media.AudioDeviceInfo.TYPE_TELEPHONY -> "the phone line"
        android.media.AudioDeviceInfo.TYPE_REMOTE_SUBMIX -> "a cast or a recording"
        else -> "output type $type"
    }

    private class SentenceSpeaker(private val engine: TextToSpeech, private val leadInMs: Long = 0, private val volume: ReplyVolume.Hold? = null) {
        /** What the engine did with this answer, for the log (KI-163). */
        val record = SpeechRecord()
        private val buffer = StringBuilder()
        private val pending = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
        private val allDone = Object()
        private var utterances = 0
        private var stopped = false   // a marker was seen; ignore everything after it
        private var dropped = false   // discard() ran, or the reply opened with the verdict: finish() takes nothing back
        private var spokeSomething = false
        /** The last moment the engine began, finished or made sound for a sentence (KI-195). */
        @Volatile private var lastSign = System.currentTimeMillis()
        private fun sign() { lastSign = System.currentTimeMillis() }

        init {
            engine.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                /** A sentence of the answer, not the silent lead-in ahead of it. */
                private fun ours(id: String?) = id != null && id != LEAD_IN
                override fun onStart(utteranceId: String?) { sign(); if (ours(utteranceId)) record.begun() }
                override fun onDone(utteranceId: String?) { sign(); if (ours(utteranceId)) record.finished(); settle(utteranceId) }
                @Deprecated("required override") override fun onError(utteranceId: String?) { settle(utteranceId) }
                override fun onError(utteranceId: String?, errorCode: Int) {
                    if (ours(utteranceId)) { record.error(errorCode); WakeLog.w(TAG, "The speech engine failed on a sentence: error code $errorCode") }
                    settle(utteranceId)
                }
                override fun onBeginSynthesis(utteranceId: String?, sampleRateInHz: Int, audioFormat: Int, channelCount: Int) {
                    if (ours(utteranceId)) record.format(sampleRateInHz, audioFormat == android.media.AudioFormat.ENCODING_PCM_16BIT, channelCount)
                }
                override fun onAudioAvailable(utteranceId: String?, audio: ByteArray?) { sign(); if (ours(utteranceId) && audio != null) record.audio(audio) }
                // An utterance cut by tts.stop() ends with onStop, not onDone. Without
                // this, Stop left the sentence "pending" and finish() waited the full
                // 60 s with `speaking` still true — every mic re-arm refused meanwhile,
                // so the wake word was deaf for a minute (OnePlus, 2026-09-04 13:55).
                override fun onStop(utteranceId: String?, interrupted: Boolean) { if (ours(utteranceId)) record.cut(); settle(utteranceId) }
                private fun settle(id: String?) {
                    if (id != null) pending.remove(id)
                    if (pending.isEmpty()) synchronized(allDone) { allDone.notifyAll() }
                }
            })
        }

        @Synchronized fun feed(token: String) {
            if (stopped || abortRequested) return
            buffer.append(token)
            // A reply that opens with the verdict is not for the ear, whatever follows it
            // ("NO_QUERY. This reads like a broadcast." was long enough to be taken for a
            // sentence and spoken before the reply was complete).
            if (utterances == 0 && SpokenReply.isVerdict(buffer.toString())) {
                buffer.setLength(0); stopped = true; dropped = true
                return
            }
            val cut = MARKERS.map { buffer.indexOf(it) }.filter { it >= 0 }.minOrNull()
            if (cut != null) {
                buffer.setLength(cut)
                stopped = true
            }
            drainSentences(force = stopped)
        }

        @Synchronized fun finish(fullReply: String) {
            if (utterances == 0 && buffer.isBlank()) {
                // Nothing streamed (non-streaming backend): speak the final text. Not after
                // discard(), and never the verdict (SpokenReply, KI-166).
                buffer.append(SpokenReply.atFinish(fullReply, nothingStreamed = true, dropped = dropped))
            }
            drainSentences(force = true)
            awaitIdle(SpeechWait.STALL_MS)
        }

        /** A sentence of the app's own, said after whatever of the model's reply was
         *  spoken, whether or not a marker has ended that part. A lone NO_QUERY waiting in
         *  the buffer is dropped: the app has decided the message deserves an answer. */
        @Synchronized fun note(text: String) {
            if (abortRequested) return
            if (SpokenReply.isVerdict(buffer.toString())) buffer.setLength(0)
            drainSentences(force = true)
            enqueue(text, flush = utterances == 0)
            stopped = true
        }

        fun speakNow(text: String) {
            enqueue(text, flush = true)
            awaitIdle(15_000)
        }

        fun spokeAnything() = spokeSomething

        /** Nothing to say: drop unspoken text before finish() would voice it. */
        @Synchronized fun discard() { buffer.setLength(0); stopped = true; dropped = true }

        /** A new reply is replacing the current one mid-turn (web search): drop what
         *  has not been spoken yet, cut what is being spoken, and accept new tokens. */
        @Synchronized fun reset() {
            buffer.setLength(0)
            stopped = false
            dropped = false
            try { engine.stop() } catch (_: Exception) {}
            pending.clear()
            synchronized(allDone) { allDone.notifyAll() }
        }

        /** Stop pressed: nothing queued matters any more; release finish() at once. */
        fun abort() {
            pending.clear()
            synchronized(allDone) { allDone.notifyAll() }
        }

        /** Cut on sentence boundaries; with force, speak whatever is left too. */
        private fun drainSentences(force: Boolean) {
            while (true) {
                val idx = sentenceEnd(buffer)
                if (idx < 0) break
                val sentence = withoutMarker(buffer.substring(0, idx + 1).trim())
                buffer.delete(0, idx + 1)
                if (sentence.isNotEmpty()) enqueue(sentence, flush = utterances == 0)
            }
            if (force && buffer.isNotBlank()) {
                val rest = withoutMarker(buffer.toString().trim())
                if (rest.isNotEmpty()) enqueue(rest, flush = utterances == 0)
                buffer.setLength(0)
            }
        }

        /** The cloud reply ends with a hidden "MEMORY: yes|no" line for the memory
         *  pipeline (conversation_engine). The page strips it; the streamed speech did
         *  not, and a Pixel reply said "memory no" out loud (Matt, 2026-10-25). */
        private fun withoutMarker(s: String): String =
            s.replace(Regex("(?i)[\\s*_`(\\[-]*(memory|remember)\\s*[*_`]*\\s*[:\\-—]\\s*(yes|no)[.!)\\]*_`\\s]*$"), "").trim()

        /** Index of a sentence terminator followed by whitespace/end, else -1. Requires a
         *  few words first so "e.g." / "1." don't trigger a one-word utterance. */
        private fun sentenceEnd(sb: StringBuilder): Int {
            var i = 0
            while (i < sb.length) {
                val c = sb[i]
                val term = c == '.' || c == '?' || c == '!' || c == '\n'
                if (term && (i + 1 >= sb.length || sb[i + 1].isWhitespace()) && i >= 12) return i
                i++
            }
            return -1
        }

        private fun enqueue(text: String, flush: Boolean) {
            if (abortRequested) return
            val spoken = cleanForSpeech(text)
            if (spoken.isBlank()) return
            val id = "zynk-${System.nanoTime()}"
            pending.add(id)
            // Here and not at the wake: only a reply that has words changes the volume.
            volume?.raise()
            var mode = if (flush) TextToSpeech.QUEUE_FLUSH else TextToSpeech.QUEUE_ADD
            if (utterances == 0 && leadInMs > 0 && engine.playSilentUtterance(leadInMs, mode, LEAD_IN) == TextToSpeech.SUCCESS) mode = TextToSpeech.QUEUE_ADD
            val r = engine.speak(spoken, mode, null, id)
            record.handed(r == TextToSpeech.SUCCESS)
            if (r == TextToSpeech.SUCCESS) { utterances++; spokeSomething = true } else pending.remove(id)
        }

        /** Waits until every sentence handed to the engine has been said. A long answer is
         *  waited for as long as the engine gives signs of speech: the wait ends early only
         *  after [stallMs] without one, or at SpeechWait.MAX_MS in all, and then the engine
         *  is silenced, so that speech never goes on after the app has said it is over and
         *  the page's Stop has gone (KI-195: a 60-second limit cut the Stop off an answer
         *  that was still being read). */
        private fun awaitIdle(stallMs: Long) {
            val started = System.currentTimeMillis()
            sign()
            var gaveUp = false
            synchronized(allDone) {
                while (pending.isNotEmpty() && !abortRequested) {
                    val now = System.currentTimeMillis()
                    if (try { engine.isSpeaking } catch (_: Exception) { false }) lastSign = now
                    if (SpeechWait.givesUp(now, started, lastSign, stallMs)) {
                        val why = if (now - started >= SpeechWait.MAX_MS) "the longest answer allowed was reached" else "no sign of speech for ${stallMs / 1000} s"
                        WakeLog.w(TAG, "The wait for the speech engine ran out with ${pending.size} ${if (pending.size == 1) "sentence" else "sentences"} still unsaid ($why); the engine is silenced")
                        gaveUp = true
                        break
                    }
                    try { allDone.wait(1_000) } catch (_: InterruptedException) { break }
                }
            }
            if (gaveUp) {
                pending.clear()
                try { engine.stop() } catch (_: Exception) {}
            }
        }

        companion object {
            private val MARKERS = listOf("MEMORY_EXTRACT", "WEB_SEARCH_NEEDED", "[kit:")   // a kit's action lines end the spoken part (2026-11-27)
            /** The short silence ahead of the first sentence on Bluetooth; not counted as speech. */
            private const val LEAD_IN = "zynk-leadin"
        }
    }
}
