package ai.containai.zynkbot

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.media.AudioRecordingConfiguration
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import java.io.File
import java.io.FileOutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.nio.FloatBuffer
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class WakeWordService : Service() {

    companion object {
        const val CHANNEL_ID = "wake_word_channel"
        const val TRANSCRIPT_CHANNEL_ID = "wake_word_transcript_channel"
        const val NOTIFICATION_ID = 1003
        const val TRANSCRIPT_NOTIFICATION_ID = 1005
        const val TAG = "WakeWordService"
        /** Longest the listener stays paused for another recording before resuming (2026-09-20). */
        private const val PAUSE_WATCHDOG_MS = 120_000L

        // openWakeWord pipeline — shapes verified empirically against the ONNX models:
        //   mel:       [1, 1280] float32  →  [1, 1, 5, 32]  (5 mel frames × 32 bins per 80ms chunk)
        //   embedding: [1, 76, 32, 1]     →  [1, 1, 1, 96]  (76 mel frames → 96-dim vector)
        //   classifier:[1, 16, 96]        →  [1, 1]          (16 embeddings → probability)
        const val SAMPLE_RATE = 16000
        const val CHUNK_SAMPLES = 1280      // 80ms per chunk at 16kHz
        const val MEL_FRAMES_PER_CHUNK = 5  // mel frames produced per 1280-sample chunk
        const val MEL_BINS = 32
        const val MEL_WINDOW = 76           // frames the embedding model expects
        const val EMB_SIZE = 96
        const val EMB_WINDOW = 16           // embeddings the classifier expects
        const val COOLDOWN_CHUNKS = 50      // ~4 seconds before re-triggering
        // ── 2026-10-19: the Siri-shaped fixes (Pixel log, TV on, 12:48–12:49) ──
        const val NO_SPEECH_MS = 6000L      // chime, then nothing said → close (was: the 30 s cap; same value as ZynkAssistantSession)
        const val WATCHDOG_MS = 60_000L     // once a minute: listener off with no reason → restart it
        const val PLAYBACK_TAIL_MS = 1000L  // ignore detections while the phone plays audio and for this long after
        // Silero VAD v5 (assets/wake-word-models/silero_vad.onnx): 16 kHz, 512-sample frames
        // with 64 samples of context, state 2×1×128. A detection counts only if some frame in
        // the last ~2 s had a voice; with no voice for 2 s the wake models are skipped.
        const val VAD_FRAME = 512
        const val VAD_CONTEXT = 64
        const val VAD_STATE = 2 * 128
        const val VAD_WINDOW_FRAMES = 62    // ~2 s of 32 ms frames
        const val VAD_SPEECH = 0.5f         // Silero's own default; on the 2026-10-19 clip set every real wake had a frame ≥ 0.5 in its last 2 s
        const val VAD_SKIP_AFTER_FRAMES = 62
        const val VAD_MAX_FAILURES = 5      // consecutive gate errors before it is switched off for this run
        const val TRIGGER_CLIP_CHUNKS = 40  // ~3.2 s: covers the models' full context (~2.5 s)
        const val TRIGGER_CLIPS_KEPT = 20   // newest clips kept under files/zynkbot/wake_triggers (phones with an enforcing verifier)
        const val TRIGGER_CLIPS_KEPT_UNVERIFIED = 60   // no verifier yet: keep enough to train one (Matt's took 33 real clips)
        const val CLIPS_NEEDED_FOR_VERIFIER = 20       // real clips before "Send my wake-word clips" lights up: one taught set (ENROLL_CLIPS)
        // Detections on audio quieter than this are ignored. Set from the Pixel's log of
        // 2026-09-08: a real "Hey Zynk" from ~20 ft measured -31.5 dBFS; ten of the
        // twenty-two false firings that morning sat between -40 and -47. Stricter still
        // while backing off.
        // Relaxed again 2026-09-08 pm: from across the room the owner's own "Hey Zynk"
        // sits at -39 to -44 dBFS, the same band as the TV, and the -42/-38 gates ate
        // it. Loudness cannot separate the two at room distance; the verifier can.
        const val SILENCE_GATE_DB = -46.0
        const val STRICT_GATE_DB = -46.0
        // Battery (2026-09-10): the three models ran on every 80 ms chunk all night while
        // the screen-off wake lock kept the CPU up, and a Pixel went from 50% to dead.
        // Below COMPUTE_GATE_DB (well under the detection gate) for QUIET_SKIP_AFTER
        // chunks in a row, nothing is computed until a chunk is loud again. The first
        // loud chunk runs immediately, so speech onset is never skipped; the stale
        // embeddings it joins are embeddings of the same silence.
        const val COMPUTE_GATE_DB = -52.0
        const val QUIET_SKIP_AFTER = 25          // 2 s of quiet before skipping starts
        const val QUIET_STATS_EVERY_CHUNKS = 3750 // ~5 min: one log line of skipped/total
        // Enforcement is decided per user by WakeVerifier.enforcesOn(): the shipped
        // verifier is trained on one owner's voice and lists that owner's user id;
        // for anyone else it only logs and collects clips (2026-09-09).
        const val STRICT_HITS = 4           // consecutive high scores needed while backing off
        const val STRICT_SCORE = 0.90f      // per-chunk score needed while backing off
        const val MISS_WINDOW_MS = 5 * 60_000L
        const val MISSES_TO_BACK_OFF = 3
        /** A spoken answer alone no longer makes a clip a training positive: the owner
         *  check must also have scored at least this. On 2026-10-31 the television got
         *  six wakes past the 0.50 line (0.56–0.90), two were answered ("How are you?",
         *  "Are you deaf?") and both were about to train the profile as the owner's
         *  voice (KI-103). Clock commands stay proof at any score; enrollment clips are
         *  labelled on their own path. */
        const val TRAIN_REAL_MIN_SCORE = 0.80f
        /** A detection the verifier rejected this surely is labelled false on the spot, so the
         *  room's own TV and radio become negatives for the next retrain (2026-11-27: the
         *  OnePlus took 122 TV triggers in a morning, none of them training material, and
         *  answered the few that scored 0.5 to 0.7). */
        const val AUTO_FALSE_MAX_SCORE = 0.15f
        /** A typed or dictated question in the app this soon after a wake the voice profile
         *  rejected means the person said "Hey Zynk", was not heard, and asked anyway: that
         *  clip is the owner's voice in a case the profile fails on, the one kind of example
         *  ordinary use never produced (a rejected wake ends in nothing, so nothing labelled
         *  it; Matt, 2026-12-04). See labelRejectedIfJustAsked(). */
        const val REJECTED_ASK_WINDOW_MS = 10_000L
        /** A wake that passes within this long of one the mid-sentence rule ignored is noted
         *  in the wake log as a likely second try (KI-190: what the rule costs). */
        const val MID_SPEECH_RETRY_MS = 20_000L
        /** "Was that you?" is asked at most this often, so a television that keeps landing
         *  in the unsure band cannot put the button up over and over. */
        const val CONFIRM_MIN_GAP_MS = 3_000L
        /** A profile built from fewer of the owner's clips than this is not trusted to call a
         *  detection "surely not the owner": the Pixel's, from 20 clips, scored Matt himself
         *  0.13 and 0.06 (2026-12-06), which filed his own voice as a negative and showed no
         *  "Was that you?". Below this, a rejection is never labelled false by the score alone. */
        const val AUTO_FALSE_MIN_REAL_CLIPS = 40
        /** Strict mode (back-off after misses) is switched off as of 2026-09-20. It was not a
         *  TV detector: three ordinary misses in five minutes (a dismissed session, a
         *  one-word transcript, a video playing nearby) locked the owner out for ten
         *  minutes, because four consecutive slices at 0.90 is above the detector's own
         *  noise on a real "Hey Zynk". The code stays, gated here, in case a gentler
         *  version is wanted later; the plan is the owner's trained verifier instead. */
        const val STRICT_MODE_ENABLED = false
        const val BACK_OFF_MS = 10 * 60_000L

        /** Called by the session / answerer when a trigger ends: `useful` = a real
         *  question was answered or a command ran; false = nothing heard or NO_QUERY. */
        @JvmStatic fun reportOutcome(useful: Boolean) { instance?.noteOutcome(useful) }

        /** The owner tapped the Z while the turn was still listening: the wake was not meant.
         *  A miss like any other, and the clip is filed "not the owner" at the owner's word,
         *  whatever the voice profile scored it (WakeVerifierTrainer.clipVerdict). */
        @JvmStatic fun reportTappedAway() { instance?.noteOutcome(useful = false, tappedAway = true) }

        /** Label the newest clip without touching the back-off: an answered question is
         *  a real "Hey Zynk" for training purposes, but only clock commands count as
         *  proof against the TV for the strict-mode logic (2026-09-13). */
        @JvmStatic fun labelClip(real: Boolean) { instance?.labelLastClip(real) }

        /** The page sent a question that no wake brought (typed, or dictated with the button). */
        @JvmStatic fun noteAsked() { instance?.labelRejectedIfJustAsked() }

        /** The owner tapped "Was that you?": the rejected wake is theirs, and the turn it
         *  should have started starts now. False when there is nothing to confirm. */
        @JvmStatic fun confirmRejected(): Boolean = instance?.confirmRejectedWake() ?: false

        /** The owner tapped No on "Was that you?": the clip is not theirs, whatever it scored. */
        @JvmStatic fun confirmDenied() { instance?.confirmDeniedWake() }

        /** "Was that you?" went unanswered for its ten seconds. */
        @JvmStatic fun confirmIgnored() { instance?.confirmIgnoredWake() }

        // ── voice enrollment (2026-10-22) ───────────────────────────────────────
        // The Voice page's "Teach Zynkbot your voice" card: the owner taps Start and says the
        // wake word ENROLL_CLIPS times; each wake is saved as a real clip and only chimes.
        // A wake counts only while the card is on screen (2026-11-03: the card asks for the
        // status every 1.5 s, so a wake more than CARD_OPEN_MS after the last ask is the
        // television talking to an empty room, not the owner teaching). The on-phone
        // trainer builds the profile from the clips (WakeVerifierTrainer). State lives in
        // one marker file so it survives restarts: active, paused, done; no file means
        // never enrolled ("paused", from before 2026-11-03, reads as active). Until a
        // profile enforces, the wake word answers nothing.
        const val ENROLL_CLIPS = 20
        const val CARD_OPEN_MS = 5_000L
        @Volatile private var cardSeenAt = 0L
        private fun cardIsOpen() = System.currentTimeMillis() - cardSeenAt < CARD_OPEN_MS
        private fun enrollMarker(context: Context) = File(context.filesDir, "zynkbot/wake-word-models/enrolling")
        @JvmStatic fun enrollmentState(context: Context): String =
            try { enrollMarker(context).readText().trim().substringBefore(' ').ifEmpty { "none" }.let { if (it == "paused") "active" else it } } catch (_: Exception) { "none" }
        /** How many clips this teaching session wants: ENROLL_CLIPS, or more when the profile
         *  from the first twenty did not test well enough and the session went on for ten more
         *  ("active 30"; 2026-12-05, Matt had taught the Pixel three times in a day). */
        @JvmStatic fun enrollTarget(context: Context): Int =
            try { enrollMarker(context).readText().trim().substringAfter(' ', "").toIntOrNull() ?: ENROLL_CLIPS } catch (_: Exception) { ENROLL_CLIPS }
        const val ENROLL_MORE = 10
        @Volatile private var enrollTraining = false
        /** Counts the teachings begun. A round's check that ends after a newer teaching began
         *  (Start over, 2027-01-02) must not write its result over the new start: a new
         *  teaching and the writing of a round's result take turns under enrollLock. */
        @Volatile private var enrollGeneration = 0
        private val enrollLock = Any()

        /** Begin, or begin again: the clip set, the phone's own profile and its training
         *  state go, so the profile that comes out of this is built from these clips alone
         *  (a wake the owner tapped away counts as "not me", which is right in use and
         *  wrong while teaching). The profile built into the APK is untouched. */
        @JvmStatic fun startEnrollment(context: Context) {
            synchronized(enrollLock) {
                var n = 0
                File(context.filesDir, "zynkbot/wake_triggers").listFiles()?.forEach { if (it.isFile && it.delete()) n++ }
                val models = File(context.filesDir, "zynkbot/wake-word-models")
                File(models, "hey_zynk_verifier.json").delete(); File(models, "verifier_training.json").delete()
                WakeVerifier.beforeFile(context).delete()   // the profile kept for comparison (KI-158) was of the voice as taught before
                models.mkdirs(); enrollMarker(context).writeText("active\n")
                WakeVerifierTrainer.resetPreview()
                enrollGeneration++
                instance?.verifier = null   // back to the built-in profile until the trainer writes one
                WakeLog.i(TAG, "Voice enrollment started: $n clip files removed; collecting $ENROLL_CLIPS wake clips")
            }
            instance?.refreshListeningNotification(0)
        }

        /** What the card shows: state, clips so far, and whether a profile enforces here.
         *  Asking also tells the service the card is on screen, which is what lets a
         *  teaching wake count. */
        @JvmStatic fun enrollmentStatus(context: Context): org.json.JSONObject {
            cardSeenAt = System.currentTimeMillis()
            val v = WakeVerifier.load(context, quiet = true)
            val state = enrollmentState(context)
            val count = clipStats(context).getInt("real")
            // The running score: computed off this thread once per new clip from the tenth on.
            if (state == "active" && count >= WakeVerifierTrainer.PREVIEW_FROM && count != WakeVerifierTrainer.previewFor && !enrollTraining) {
                val dir = instance?.loadedModelDir
                Thread { try { WakeVerifierTrainer.previewIfDue(context, dir) } catch (_: Exception) {} }.start()
            }
            val keep = if (WakeVerifierTrainer.previewFor > 0) Math.round(WakeVerifierTrainer.previewKeep * 100) else -1
            val stop = if (WakeVerifierTrainer.previewFor > 0) Math.round(WakeVerifierTrainer.previewStop * 100) else -1
            return org.json.JSONObject().put("state", state).put("count", count)
                .put("needed", enrollTarget(context)).put("enforcing", v?.enforcesOn(context) == true).put("profile", v?.trained ?: "")
                .put("elsewhere", v?.taughtElsewhere == true).put("device", v?.device ?: "")
                .put("keep", keep).put("stop", stop).put("keepBar", Math.round(WakeVerifierTrainer.AUTO_ENFORCE_KEEP * 100 + 0.5f))
                .put("training", enrollTraining)
        }

        /** Counts behind the Voice-settings "Send my wake-word clips" button. */
        @JvmStatic fun clipStats(context: Context): org.json.JSONObject {
            val dir = File(context.filesDir, "zynkbot/wake_triggers")
            val wavs = dir.listFiles { f -> f.name.endsWith(".wav") } ?: emptyArray()
            var real = 0; var falseCount = 0
            for (w in wavs) {
                val stem = w.name.removeSuffix(".wav")
                if (File(dir, "$stem.real").exists()) real++ else if (File(dir, "$stem.false").exists()) falseCount++
            }
            return org.json.JSONObject().put("total", wavs.size).put("real", real).put("false", falseCount).put("needed", CLIPS_NEEDED_FOR_VERIFIER)
        }

        /** Every clip with its labels and score files, zipped into the cache dir for the
         *  share sheet. Nothing is sent by this code; the user picks where it goes. */
        @JvmStatic fun zipClips(context: Context): File? {
            val dir = File(context.filesDir, "zynkbot/wake_triggers")
            val files = dir.listFiles()?.filter { it.isFile } ?: return null
            if (files.isEmpty()) return null
            val out = File(context.cacheDir, "zynkbot-wake-clips-${SimpleDateFormat("yyyyMMdd-HHmm", Locale.US).format(Date())}.zip")
            java.util.zip.ZipOutputStream(FileOutputStream(out)).use { zip ->
                for (f in files.sortedBy { it.name }) {
                    zip.putNextEntry(java.util.zip.ZipEntry(f.name))
                    f.inputStream().use { it.copyTo(zip) }
                    zip.closeEntry()
                }
            }
            return out
        }
        /** True while backing off after repeated fruitless triggers. */
        @JvmStatic fun isStrict(): Boolean = (instance?.strictUntil ?: 0L) > System.currentTimeMillis()

        // Vosk model shared from VoskBridge so screen-off dictation doesn't reload it.
        @Volatile var sharedVoskModel: org.vosk.Model? = null

        // The running service: ZynkAssistantSession, VoskBridge and NativeVoiceAnswerer
        // reach its stream through dictate() / beginTurn() / endTurn().
        @Volatile var instance: WakeWordService? = null

        // ── 2026-10-20 rebuild: one owner, one stream, one state ──────────────
        const val TURN_MAX_MS = 180_000L       // a turn (chime → reply spoken) longer than this is closed by the watchdog
        const val DICTATION_MAX_MS = 60_000L   // a dictation that outlives its own 30 s cap by this much is aborted
        const val PAUSE_MAX_MS = PAUSE_WATCHDOG_MS   // paused for another recording: resume regardless after this
        const val CALL_END_GRACE_MS = 1500L          // the audio mode goes normal a moment before the call lets go of the microphone
        const val CHIME_SETTLE_MS = 350L       // dictation after a chime drops this much: the chime's tail reached Whisper as speech (15:07, "Beep!")

        /** MainActivity sets this to push the state name into the page
         *  (window.__wakeWordState); null when the page is not around. */
        @Volatile var onStateChanged: ((String) -> Unit)? = null
    }

    private var ortEnv: OrtEnvironment? = null
    private var melSession: OrtSession? = null
    private var embSession: OrtSession? = null
    private var kwsSession: OrtSession? = null

    // ── speech gate (Silero VAD, 2026-10-19) ──────────────────────────────────
    // Optional: a missing or unloadable model logs once and the detector runs ungated.
    private var vadSession: OrtSession? = null
    private var vadState = FloatArray(VAD_STATE)
    private val vadContext = FloatArray(VAD_CONTEXT)
    private val vadCarry = FloatArray(VAD_FRAME + CHUNK_SAMPLES)
    private var vadCarryLen = 0
    private val vadRecent = ArrayDeque<Float>()     // last ~2 s of speech probabilities
    private var vadFramesSinceSpeech = 0
    private var vadSkipped = 0L
    private var vadFailures = 0
    private fun vadRecentMax(): Float { var m = 0f; for (p in vadRecent) if (p > m) m = p; return m }

    /** Feed one 80 ms chunk to the VAD in 512-sample frames (leftover carried over). */
    private fun runVad(env: OrtEnvironment, vad: OrtSession, audio: FloatArray) {
        System.arraycopy(audio, 0, vadCarry, vadCarryLen, audio.size)
        vadCarryLen += audio.size
        var off = 0
        val input = FloatArray(VAD_CONTEXT + VAD_FRAME)
        while (vadCarryLen - off >= VAD_FRAME) {
            System.arraycopy(vadContext, 0, input, 0, VAD_CONTEXT)
            System.arraycopy(vadCarry, off, input, VAD_CONTEXT, VAD_FRAME)
            val inT = OnnxTensor.createTensor(env, FloatBuffer.wrap(input), longArrayOf(1, (VAD_CONTEXT + VAD_FRAME).toLong()))
            val stT = OnnxTensor.createTensor(env, FloatBuffer.wrap(vadState), longArrayOf(2, 1, 128))
            val srT = OnnxTensor.createTensor(env, java.nio.LongBuffer.wrap(longArrayOf(SAMPLE_RATE.toLong())), longArrayOf())
            val results = vad.run(mapOf("input" to inT, "state" to stT, "sr" to srT))
            val p = (results[0] as OnnxTensor).floatBuffer.get(0)
            val st = (results[1] as OnnxTensor).floatBuffer
            val newState = FloatArray(VAD_STATE); st.get(newState); vadState = newState
            results.close(); inT.close(); stT.close(); srT.close()
            System.arraycopy(vadCarry, off + VAD_FRAME - VAD_CONTEXT, vadContext, 0, VAD_CONTEXT)
            vadRecent.addLast(p)
            while (vadRecent.size > VAD_WINDOW_FRAMES) vadRecent.removeFirst()
            if (p >= VAD_SPEECH) vadFramesSinceSpeech = 0 else vadFramesSinceSpeech++
            off += VAD_FRAME
        }
        if (off > 0) { System.arraycopy(vadCarry, off, vadCarry, 0, vadCarryLen - off); vadCarryLen -= off }
    }

    private fun resetVad() {
        vadState = FloatArray(VAD_STATE); java.util.Arrays.fill(vadContext, 0f)
        vadCarryLen = 0; vadRecent.clear(); vadFramesSinceSpeech = 0
    }

    // ── playback suppression (2026-10-19) ─────────────────────────────────────
    // The phone knows when it is playing sound (a notification tone, an app's "boing",
    // a video, our own chime or reply). A detection during playback or in the second
    // after it is ignored: the model heard the speaker, not a person. Trade-off, stated
    // plainly: "Hey Zynk" does not work while this phone is playing music. The echo
    // canceller MicStream attaches is the eventual way out of that; whether
    // this phone's actually removes the speaker signal is logged, not assumed.
    private var playbackCallback: AudioManager.AudioPlaybackCallback? = null
    @Volatile private var playbackActive = false
    @Volatile private var lastPlaybackEndMs = 0L
    private fun playbackRecently(): Boolean = playbackActive || System.currentTimeMillis() - lastPlaybackEndMs < PLAYBACK_TAIL_MS

    private fun registerPlaybackWatch() {
        if (playbackCallback != null) return
        try {
            val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
            val cb = object : AudioManager.AudioPlaybackCallback() {
                override fun onPlaybackConfigChanged(configs: MutableList<AudioPlaybackConfiguration>) {
                    val active = configs.isNotEmpty()
                    if (playbackActive && !active) lastPlaybackEndMs = System.currentTimeMillis()
                    playbackActive = active
                }
            }
            am.registerAudioPlaybackCallback(cb, Handler(Looper.getMainLooper()))
            playbackCallback = cb
            playbackActive = am.activePlaybackConfigurations.isNotEmpty()
        } catch (e: Exception) { WakeLog.w(TAG, "Playback watch unavailable: ${e.message}") }
    }

    private fun unregisterPlaybackWatch() {
        val cb = playbackCallback ?: return
        playbackCallback = null
        try { (getSystemService(Context.AUDIO_SERVICE) as AudioManager).unregisterAudioPlaybackCallback(cb) } catch (_: Exception) {}
    }

    // ── watchdog ──────────────────────────────────────────────────────────────
    // Once a minute: the net under the state machine. A state whose stream should be
    // open but is not is reopened; a pause for a recording that no longer exists is
    // lifted; a turn or a dictation that never ended is closed. In a correct run this
    // never fires; when it does, the log line says which path failed to send its event.
    private val watchdogHandler = Handler(Looper.getMainLooper())
    private val watchdog = object : Runnable {
        override fun run() {
            try { watchdogTick() } catch (e: Exception) { WakeLog.w(TAG, "Watchdog: ${e.message}") }
            watchdogHandler.postDelayed(this, WATCHDOG_MS)
        }
    }

    private fun watchdogTick() {
        val now = System.currentTimeMillis()
        val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        // Backstop for the call watch: phones below Android 12 have no mode listener, so
        // a call is noticed here, within a minute, and its end likewise.
        val callNow = isCallMode(am.mode)
        if (callNow != inCall && !callEndPending && (mic.state == MicState.State.LISTENING || mic.state == MicState.State.PAUSED)) {
            inCall = callNow
            WakeLog.w(TAG, if (callNow) "Watchdog: the phone is in a call — pausing" else "Watchdog: the call has ended — resuming")
            events.execute { updateForeign() }
            return
        }
        when (mic.state) {
            MicState.State.LISTENING -> if (!stream.isOpen) {
                WakeLog.w(TAG, "Watchdog: listening but the stream is closed — reopening")
                events.execute { apply(MicState.Event.StreamLost) }
            }
            MicState.State.PAUSED -> if (inCall) {
                // A call lasts as long as it lasts; the mode says when it ends.
            } else {
                val others = am.activeRecordingConfigurations.filter { it.clientAudioSessionId != stream.sessionId }
                if (others.isEmpty()) {
                    WakeLog.w(TAG, "Watchdog: paused for a recording that no longer exists — resuming")
                    otherRecording = false
                    events.execute { updateForeign() }
                } else if (now - pausedAt > PAUSE_MAX_MS) {
                    // A page dictation stream that broke and was never released kept this
                    // paused for 13 minutes (Pixel, 2026-09-19). Nothing legitimately records
                    // for that long, and Android lets one app capture twice.
                    WakeLog.w(TAG, "Watchdog: still paused for another recording after ${PAUSE_MAX_MS / 1000} s — resuming anyway")
                    otherRecording = false
                    events.execute { updateForeign() }
                }
            }
            // Not while the answer is still coming out of the speaker: a long answer is not a stuck turn (KI-195).
            MicState.State.TURN -> if (SpeechWait.turnExpired(now - turnStartedAt, NativeVoiceAnswerer.soundNow(), TURN_MAX_MS)) {
                WakeLog.w(TAG, "Watchdog: a turn has been open for ${(now - turnStartedAt) / 1000} s — closing it")
                events.execute { apply(MicState.Event.Expired) }
            }
            MicState.State.DICTATING -> if (now - (dictation?.startedAt ?: now) > DICTATION_MAX_MS) {
                WakeLog.w(TAG, "Watchdog: a dictation has run for ${DICTATION_MAX_MS / 1000} s — aborting it")
                events.execute { apply(MicState.Event.Expired) }
            }
            else -> {}
        }
    }

    private val melBuffer = ArrayDeque<FloatArray>()
    private val embBuffer = ArrayDeque<FloatArray>()
    private var cooldownRemaining = 0
    private var consecutiveHighScores = 0

    // ── false-trigger mitigations (2026-09-08) ─────────────────────────────
    // 21 firings in 32 minutes with the TV on, scores 0.87–1.0, verified identical on
    // desktop replay: the model itself is the problem and only a retrained verifier
    // fixes detection. Until then, three cheap defences against the annoyance:
    //  1. silence gate — six of those firings were on near-silent audio;
    //  2. back-off — after three fruitless sessions in five minutes, demand a much
    //     stronger detection for ten minutes;
    //  3. faster close on no speech (in ZynkAssistantSession).
    private var verifier: WakeVerifier? = null
    private var verifierStamp = -1L                    // modification time of the profile file the loaded verifier came from

    /** The verifier for the profile file as it is now: reloaded when the file changed
     *  (the trainer wrote one, a profile arrived by sync or restore, or teaching again
     *  removed it). Cheap: one stat per wake. */
    private fun currentVerifier(): WakeVerifier? {
        val f = WakeVerifier.profileFile(this)
        val stamp = if (f.isFile) f.lastModified() else 0L
        if (stamp != verifierStamp) { verifier = WakeVerifier.load(this); verifierStamp = stamp }
        return verifier
    }
    private var oldVerifier: WakeVerifier? = null
    private var oldVerifierStamp = -2L
    /** The profile the rules before 2026-12-09 left in use, if the trainer kept one
     *  (WakeVerifier.beforeFile): scored beside the profile in use, for the log only. */
    private fun oldProfile(): WakeVerifier? {
        val f = WakeVerifier.beforeFile(this)
        val stamp = if (f.isFile) f.lastModified() else -1L
        if (stamp != oldVerifierStamp) { oldVerifier = if (stamp < 0L) null else WakeVerifier.loadBefore(this); oldVerifierStamp = stamp }
        return oldVerifier
    }
    private val recentMisses = ArrayDeque<Long>()      // wall-clock ms of empty / NO_QUERY sessions
    @Volatile private var strictUntil = 0L             // while now < strictUntil: 4 hits, score ≥ 0.9

    /** Stem of the newest trigger clip, so its outcome can be written next to it. */
    @Volatile private var lastClipStem: String? = null
    @Volatile private var lastVerifierScore = -1f   // owner-check score of the trigger that went through
    /** The newest clip the voice profile rejected without being sure (score above
     *  AUTO_FALSE_MAX_SCORE), and when: a question in the app within REJECTED_ASK_WINDOW_MS
     *  labels it real. */
    @Volatile private var lastRejectedStem: String? = null
    @Volatile private var lastRejectedAt = 0L
    /** The newest rejected clip is one a mature profile was sure about, held back from the
     *  "false" label only because the owner is being asked; unanswered, it gets the label. */
    @Volatile private var lastRejectedSure = false
    /** When the mid-sentence rule last ignored a detection, and how long its sound ran. */
    @Volatile private var midSpeechIgnoredAt = 0L
    @Volatile private var midSpeechIgnoredRun = 0f

    /** Records how the newest trigger ended, next to its clip: `.real` or `.false`.
     *  Labelled clips are the training set for the personal verifier (no upload;
     *  the files stay under files/zynkbot/wake_triggers). */
    private fun labelLastClip(real: Boolean, proof: Boolean = false, tappedAway: Boolean = false) {
        val stem = lastClipStem ?: return
        try {
            val dir = File(filesDir, "zynkbot/wake_triggers")
            val realFile = File(dir, "$stem.real"); val falseFile = File(dir, "$stem.false")
            // The owner's own word about this clip stands: no later report of the same clip
            // (a turn's second report, an answer the page marks) takes it back.
            if (!tappedAway && try { falseFile.readText().startsWith(WakeVerifierTrainer.FALSE_SAID) } catch (_: Exception) { false }) return
            when (WakeVerifierTrainer.clipVerdict(real, proof, tappedAway, lastVerifierScore)) {
                WakeVerifierTrainer.ClipVerdict.NOT_OWNER_SAID -> {
                    // Tapped away while it was still listening (KI-190): until 2026-12-17 this
                    // went the way of a turn that came to nothing, so a wake the profile had
                    // scored 0.80 or more taught nothing however often it was tapped away.
                    realFile.delete()
                    falseFile.writeText("${WakeVerifierTrainer.FALSE_TAPPED}\n")
                    WakeLog.i(TAG, "Clip filed as not the owner: the wake was tapped away while listening (owner score %.3f)".format(Locale.US, lastVerifierScore))
                }
                WakeVerifierTrainer.ClipVerdict.NOTHING_LOW_SCORE -> {
                    // Answered, but not surely the owner: left out of training either way
                    // (a stale "false" from an earlier report in the same session goes too).
                    falseFile.delete()
                    WakeLog.i(TAG, "Clip not used for training: answered, but owner score %.3f < %.2f".format(Locale.US, lastVerifierScore, TRAIN_REAL_MIN_SCORE))
                }
                WakeVerifierTrainer.ClipVerdict.NOTHING_SURE_OWNER ->
                    // The turn came to nothing, but the profile was sure this was the owner: the
                    // clip is not filed "not the owner" (KI-158). In a loud car the question is
                    // not understood and every such wake was teaching the phone to reject its
                    // owner there. A label the same turn already earned stays: a tap on the Z
                    // to stop a spoken answer does not turn an answered wake into a negative.
                    WakeLog.i(TAG, "Clip not filed as not the owner: the turn came to nothing, but owner score %.3f >= %.2f".format(Locale.US, lastVerifierScore, TRAIN_REAL_MIN_SCORE))
                // A trigger reports its outcome more than once as it moves through the session
                // (fruitless first, then answered), so the last report has to win. Without this
                // 27 of 87 clips carried both labels and were useless for training (KI-076).
                WakeVerifierTrainer.ClipVerdict.OWNER -> { falseFile.delete(); realFile.writeText("real\n") }
                WakeVerifierTrainer.ClipVerdict.NOT_OWNER_GUESS -> { realFile.delete(); falseFile.writeText("false empty\n") }
            }
        } catch (e: Exception) { WakeLog.w(TAG, "Could not label clip: ${e.message}") }
    }

    /** A question was sent in the app with no wake behind it. If the voice profile rejected a
     *  wake in the last REJECTED_ASK_WINDOW_MS, the person said "Hey Zynk", was not heard and
     *  asked anyway: label that clip real, so the next retrain learns the case the profile
     *  failed on. Only the unsure band qualifies: a clip the profile was sure about is the TV,
     *  and in a room with the TV on a question typed within ten seconds of one of its triggers
     *  is a coincidence, not evidence (the OnePlus took 122 TV triggers in one morning). */
    private fun labelRejectedIfJustAsked() {
        if (lastRejectedSure) return   // the sure band is claimed by the button, not by a coincidence
        val stem = lastRejectedStem ?: return
        val age = System.currentTimeMillis() - lastRejectedAt
        lastRejectedStem = null
        if (age > REJECTED_ASK_WINDOW_MS) return
        try {
            val dir = File(filesDir, "zynkbot/wake_triggers")
            if (!File(dir, "$stem.feat").exists()) return   // the features are what the trainer uses
            File(dir, "$stem.false").delete()
            File(dir, "$stem.real").writeText("real confirmed\n")
            WakeLog.i(TAG, "Rejected wake labelled real: a question followed it %.1f s later (%s)".format(Locale.US, age / 1000f, stem))
            trainVerifierInBackground()   // one more real clip: retrain when enough have accumulated
        } catch (e: Exception) { WakeLog.w(TAG, "Could not label the rejected clip: ${e.message}") }
    }

    @Volatile private var lastConfirmAskedAt = 0L
    /** A young profile does not ask before this (WakeVerifierTrainer.askAboutRejection):
     *  set by a No and by a card nobody answered, cleared by a Yes. */
    @Volatile private var confirmQuietUntil = 0L

    /** A wake the profile rejected, with the screen on and the phone not playing: ask. The owner
     *  is most likely holding the phone and about to say it again; one tap teaches the
     *  profile the very case it failed on, where repeating only taught it the try it
     *  already knew (Matt, 2026-12-06: the Pixel took three tries, its profile at 20 clips).
     *  Silent, screen-on only, never during a turn. Which rejections ask is
     *  WakeVerifierTrainer.askAboutRejection: the ones the profile was in doubt about, and
     *  for a young profile the low-scoring ones too, quiet for ten minutes after a No or an
     *  unanswered card. A sure one left unanswered is labelled false. */
    private fun canAskWasThatYou(): Boolean =
        System.currentTimeMillis() - lastConfirmAskedAt >= CONFIRM_MIN_GAP_MS &&
            !ZynkAssistantService.sessionActive &&
            ZynkAssistantService.instance != null &&
            getSystemService(PowerManager::class.java).isInteractive

    /** Put the button up. False when the system would not show it. */
    private fun askWasThatYou(): Boolean {
        val assistant = ZynkAssistantService.instance ?: return false
        lastConfirmAskedAt = System.currentTimeMillis()
        if (!assistant.triggerConfirm()) return false
        WakeLog.i(TAG, "Asked \"Was that you?\" about the rejected wake")
        return true
    }

    /** The button was up for its ten seconds and nobody tapped it. A clip a mature profile
     *  was sure about is then what it would have been without the question: not the owner. */
    private fun confirmIgnoredWake() {
        confirmQuietUntil = System.currentTimeMillis() + WakeVerifierTrainer.CONFIRM_QUIET_MS
        if (!lastRejectedSure) return
        lastRejectedSure = false
        val stem = lastRejectedStem ?: return
        lastRejectedStem = null
        labelFalse(stem, "\"Was that you?\" went unanswered")
    }

    private fun confirmDeniedWake() {
        confirmQuietUntil = System.currentTimeMillis() + WakeVerifierTrainer.CONFIRM_QUIET_MS
        lastRejectedSure = false
        val stem = lastRejectedStem ?: return
        lastRejectedStem = null
        labelFalse(stem, "the owner tapped No", said = true)
    }

    /** `said`: the owner answered No. Only that label is taken at its word by the trainer;
     *  every other "not the owner" is the app's guess and gets its second look (KI-158). */
    private fun labelFalse(stem: String, why: String, said: Boolean = false) {
        try {
            val dir = File(filesDir, "zynkbot/wake_triggers")
            if (File(dir, "$stem.real").exists()) return
            File(dir, "$stem.false").writeText(if (said) "${WakeVerifierTrainer.FALSE_SAID}\n" else "false auto\n")
            WakeLog.i(TAG, "Rejected wake labelled false: $why ($stem)")
            trainVerifierInBackground(delayMs = 5_000)   // retrains only once enough new negatives have arrived
        } catch (e: Exception) { WakeLog.w(TAG, "Could not label the rejected clip: ${e.message}") }
    }

    private fun confirmRejectedWake(): Boolean {
        confirmQuietUntil = 0L
        val stem = lastRejectedStem ?: return false
        lastRejectedStem = null
        lastRejectedSure = false
        try {
            val dir = File(filesDir, "zynkbot/wake_triggers")
            if (File(dir, "$stem.feat").exists()) {   // the features are what the trainer uses
                File(dir, "$stem.false").delete()
                File(dir, "$stem.real").writeText("real confirmed\n")   // vouched for: kept longest (WakeVerifierTrainer.clipsToDrop)
                WakeLog.i(TAG, "Rejected wake labelled real: the owner tapped \"Was that you?\" ($stem)")
                trainVerifierInBackground()   // one more real clip: retrain when enough have accumulated
            }
        } catch (e: Exception) { WakeLog.w(TAG, "Could not label the confirmed clip: ${e.message}") }
        // The turn that follows has no clip of its own: how it ends must not relabel the
        // one the owner just vouched for, nor an older one.
        lastClipStem = null
        lastVerifierScore = -1f
        onWake()
        return true
    }

    private fun noteOutcome(useful: Boolean, tappedAway: Boolean = false) {
        // Only commands report useful = true: proof at any score. A tap counts as the owner's
        // word about a clip only in the turn that clip's wake opened.
        labelLastClip(useful, proof = useful, tappedAway = tappedAway && wakeTurn)
        val now = System.currentTimeMillis()
        synchronized(recentMisses) {
            if (useful) {
                recentMisses.clear()
                if (strictUntil > now) { strictUntil = 0L; WakeLog.i(TAG, "Real question answered — leaving strict mode") }
                trainVerifierInBackground()   // one more real clip: retrain when enough have accumulated
                return
            }
            trainVerifierInBackground(delayMs = 5_000)   // one more false clip (NO_QUERY): retrain when enough have accumulated
            recentMisses.addLast(now)
            while (recentMisses.isNotEmpty() && now - recentMisses.first() > MISS_WINDOW_MS) recentMisses.removeFirst()
            if (STRICT_MODE_ENABLED && recentMisses.size >= MISSES_TO_BACK_OFF && strictUntil < now) {
                strictUntil = now + BACK_OFF_MS
                WakeLog.i(TAG, "${recentMisses.size} fruitless triggers in 5 min — strict mode for 10 min (need $STRICT_HITS hits ≥ $STRICT_SCORE)")
            }
        }
    }

    private var quietRun = 0
    private var quietSkipped = 0L
    private var quietTotal = 0L

    /** RMS of one chunk in dBFS (cheap: 1280 multiplies). */
    private fun chunkLevelDb(pcm16: ShortArray): Double {
        var sum = 0.0
        for (v in pcm16) { val f = v / 32768.0; sum += f * f }
        val rms = Math.sqrt(sum / pcm16.size.coerceAtLeast(1))
        return 20.0 * Math.log10(Math.max(rms, 1e-9))
    }

    /** RMS of the last ~3 s in dBFS; -47 dB is far below speech at any distance. */
    private fun recentLevelDb(): Double {
        var sum = 0.0; var n = 0L
        for (chunk in recentChunks) { for (v in chunk) { val f = v / 32768.0; sum += f * f; n++ } }
        if (n == 0L) return -100.0
        val rms = Math.sqrt(sum / n)
        return 20.0 * Math.log10(Math.max(rms, 1e-9))
    }

    // ── microphone ownership (2026-10-20 rebuild) ─────────────────────────────
    // One state (MicState), one stream (MicStream), one entry point (apply). Every
    // start, stop, pause and re-arm that used to be its own path is an event into
    // apply(); the state machine says what to do, and this service does it. See
    // ~/Documents/Zynk_related/claude_notes/wake_word_audit_2026-10-20.md for the
    // fourteen paths and fifteen flags this replaced.
    private val mic = MicState { line -> WakeLog.i(TAG, "State: $line") }
    private val stream = MicStream(TAG)
    private val detectorSink = MicStream.Sink { pcm, _ -> processChunk(pcm) }
    @Volatile private var dictation: Dictation? = null
    /** Events from Android callbacks and other threads, applied one at a time in order. */
    private val events = Executors.newSingleThreadExecutor { r -> Thread(r, "WakeWordEvents") }
    @Volatile private var turnStartedAt = 0L
    /** The turn in progress was opened by a wake, whose clip is then [lastClipStem]. */
    @Volatile private var wakeTurn = false
    @Volatile private var chimeEndedAt = 0L
    @Volatile private var pausedAt = 0L
    // The two reasons the microphone is someone else's. The state machine sees one
    // condition (foreignActive), raised when either starts and lowered when both have ended.
    @Volatile private var otherRecording = false   // another app records (the recording watch)
    @Volatile private var inCall = false           // the phone is in a call (the audio mode)
    @Volatile private var isForegrounded = false // guards against double startForeground on Android 14+
    private var threshold = 0.5f
    private var lastModelDir: String? = null     // the page's model directory; reloaded on every page-on
    private var loadedModelDir: String? = null   // dir the resident ONNX sessions were loaded from; null = none loaded
    // A load still in flight when the page turns Hey Zynk off sees the generation move
    // on and discards what it loaded (KI-097).
    private val modelLock = Any()
    private var loadGeneration = 0
    private var wakeLock: PowerManager.WakeLock? = null      // detection wake lock (25s, screen-off flow)
    private var audioWakeLock: PowerManager.WakeLock? = null // CPU wake lock for the stream while the screen is off

    /** The current state, for the page and for callers deciding whether to use the service's stream. */
    fun state(): MicState.State = mic.state
    val isOn: Boolean get() = mic.state != MicState.State.OFF

    // Other apps' recordings. Zynkbot must never take the microphone away from an app
    // the user is talking to (OnePlus 2026-09-04 14:13: the Claude app's voice mode
    // started, its start tone fired the wake word, and our session grabbed the mic).
    // Android reports every active recording; any that is not our one stream pauses
    // us, and we resume when it ends. Our own dictation runs on the same stream, so
    // it never looks foreign here (it used to, which routed every hand-off of our own
    // through this watch).
    private var recordingCallback: AudioManager.AudioRecordingCallback? = null

    // The last ~3 s of microphone audio and the model's score per chunk, so each firing
    // can be saved, listened to, and replayed offline against the exact same numbers.
    private val recentChunks = ArrayDeque<ShortArray>()
    private val recentScores = ArrayDeque<Float>()

    // Keeps the CPU running the ONNX inference loop when the screen is off.
    private val screenReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            when (intent?.action) {
                Intent.ACTION_SCREEN_OFF -> acquireAudioWakeLock()
                Intent.ACTION_SCREEN_ON  -> releaseAudioWakeLock()
            }
        }
    }

    private fun acquireAudioWakeLock() {
        if (audioWakeLock?.isHeld == true) return
        val pm = getSystemService(PowerManager::class.java)
        audioWakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "zynkbot:audio_loop")
        audioWakeLock?.acquire()
        WakeLog.i(TAG, "Audio loop CPU wake lock acquired")
    }

    private fun releaseAudioWakeLock() {
        try { if (audioWakeLock?.isHeld == true) audioWakeLock?.release() } catch (_: Exception) {}
        audioWakeLock = null
        WakeLog.i(TAG, "Audio loop CPU wake lock released")
    }

    inner class LocalBinder : android.os.Binder() {
        fun getService(): WakeWordService = this@WakeWordService
    }

    override fun onBind(intent: Intent?): IBinder = LocalBinder()

    override fun onCreate() {
        super.onCreate()
        instance = this
        WakeLog.init(this)   // wake lines to files/zynkbot/logs/wake.log as well as logcat (2026-10-24)
        createNotificationChannel()
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
        }
        registerReceiver(screenReceiver, filter)
        registerRecordingWatch()
        registerPlaybackWatch()
        registerCallWatch()
        watchdogHandler.postDelayed(watchdog, WATCHDOG_MS)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // No intent means Android restarted us (START_STICKY) after the process died: a
        // crash, a swipe from Recents (KI-077 exits the process), an update. Until
        // 2026-11-26 this returned START_NOT_STICKY and did nothing, so the service
        // existed with no models and no stream: the page and WakeBoot both saw it as
        // "running", and the phone heard nothing until the app was opened (KI-109,
        // part two; seen seven mornings running on the OnePlus). Resume from the
        // switch the page keeps in WakeBoot, as a boot start does.
        val restarted = intent == null
        if (restarted && !WakeBoot.heyZynkEnabled(this)) {
            WakeLog.i(TAG, "Restarted by Android with Hey Zynk off: stopping")
            stopSelf()
            return START_NOT_STICKY
        }
        threshold = intent?.getFloatExtra("threshold", 0.5f) ?: WakeBoot.threshold(this)
        val modelDir = intent?.getStringExtra("modelDir") ?: WakeBoot.modelDir(this)
        if (restarted) {
            if (!File(modelDir).isDirectory) {
                WakeLog.w(TAG, "Restarted by Android but the wake-word models are not there: stopping")
                stopSelf()
                return START_NOT_STICKY
            }
            WakeLog.i(TAG, "Restarted by Android after the process died: resuming the listener (threshold=%.2f)".format(Locale.US, threshold))
        }

        // Only call startForeground once per service lifecycle. On Android 14+,
        // calling startForeground(MICROPHONE) from background context throws SecurityException
        // and kills the service mid-flow (e.g. during screen-off Vosk dictation).
        if (!isForegrounded) {
            val notification = listeningNotification()

            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
                } else {
                    // Android 13 and older: the call without a type takes the type the
                    // manifest gives this service, which is "microphone". Until 2026-12-28
                    // the data-sync type was passed here; Android 10 to 13 refuse a type
                    // the manifest does not name for the service, so "Hey Zynk" stopped
                    // itself at once on those versions (KI-265).
                    startForeground(NOTIFICATION_ID, notification)
                }
                isForegrounded = true
            } catch (e: Exception) {
                // SecurityException on Android 14 (microphone type from the
                // background); ForegroundServiceStartNotAllowedException — an
                // IllegalStateException, not a SecurityException — on Android 12+
                // when the app is in the background. The sync service crashed the
                // app on exactly that one (2026-09-14); catch everything here.
                WakeLog.w(TAG, "Cannot start as a foreground service now: ${e.javaClass.simpleName}: ${e.message}")
                // After a restart there is no page to tell: offer the tap that opens the app.
                if (restarted) WakeBoot.offNotice(this)
                stopSelf()
                return START_NOT_STICKY
            }
        }

        // Pre-load the Vosk model in the background: the app's mic button and the assistant
        // session's Vosk choice share it (Dictation.kt) and start without a reload.
        if (sharedVoskModel == null) {
            Thread {
                val voskDir = File(filesDir, "vosk-model")
                if (voskDir.exists()) {
                    try {
                        sharedVoskModel = org.vosk.Model(voskDir.absolutePath)
                        WakeLog.i(TAG, "Vosk model pre-loaded for screen-off dictation")
                    } catch (e: Exception) {
                        WakeLog.w(TAG, "Vosk pre-load failed: ${e.message}")
                    }
                }
            }.start()
        }

        // The page sends several starts per toggle (its effects, plus one on every lock
        // and unlock). The state machine takes the first and ignores the rest.
        lastModelDir = modelDir
        events.execute { apply(MicState.Event.PageOn) }
        return START_STICKY
    }

    override fun onDestroy() {
        isForegrounded = false
        try { unregisterReceiver(screenReceiver) } catch (_: Exception) {}
        unregisterRecordingWatch()
        unregisterPlaybackWatch()
        unregisterCallWatch()
        watchdogHandler.removeCallbacks(watchdog)
        // Synchronously: the process may be going away with us.
        apply(MicState.Event.PageOff)
        releaseWakeLock()
        releaseAudioWakeLock()
        NativeVoiceAnswerer.shutdown()
        events.shutdown()
        instance = null
        super.onDestroy()
    }

    // ── the single entry point ────────────────────────────────────────────────

    /** Apply one event and carry out what the state machine says. True if it was
     *  accepted. Synchronized: actions never interleave. May block up to 500 ms while
     *  closing the stream; never call it with a lock the audio thread may need. */
    @Synchronized
    private fun apply(event: MicState.Event): Boolean {
        val actions = mic.on(event) ?: return false
        // Which turns a wake opened (KI-190): a tap on the Z says something about the newest
        // wake's clip only in the turn that wake opened, not in one the assistant gesture
        // or the page opened hours later.
        if (event is MicState.Event.Wake) wakeTurn = true
        else if (mic.state != MicState.State.TURN && mic.state != MicState.State.DICTATING) wakeTurn = false
        onStateChanged?.let { cb -> try { cb(mic.state.name.lowercase()) } catch (_: Exception) {} }
        when (event) {
            is MicState.Event.Wake, is MicState.Event.TurnBegun, is MicState.Event.DictationEnded -> turnStartedAt = System.currentTimeMillis()
            is MicState.Event.ForeignStarted -> pausedAt = System.currentTimeMillis()
            else -> {}
        }
        for (a in actions) when (a) {
            MicState.Action.LOAD_MODELS -> {
                val gen = synchronized(modelLock) { ++loadGeneration }
                val dir = lastModelDir ?: continue
                Thread { loadModels(dir, gen) }.start()
            }
            MicState.Action.UNLOAD_MODELS -> unloadModels()
            MicState.Action.OPEN_STREAM -> openStream()
            MicState.Action.CLOSE_STREAM -> stream.close()
            MicState.Action.SINK_DETECTOR -> { resetDetector(); stream.sink = detectorSink }
            MicState.Action.SINK_DICTATION -> stream.sink = dictation
            MicState.Action.SINK_NONE -> stream.sink = null
            MicState.Action.ABORT_DICTATION -> { val d = dictation; dictation = null; d?.cancel() }
        }
        return true
    }

    private fun openStream() {
        stream.onLost = { why ->
            WakeLog.e(TAG, "Microphone stream lost: $why")
            events.execute { apply(MicState.Event.StreamLost) }
        }
        if (!stream.open()) {
            WakeLog.e(TAG, "Microphone could not be opened — the watchdog retries in a minute")
            return
        }
        val pm = getSystemService(PowerManager::class.java)
        if (!pm.isInteractive) acquireAudioWakeLock()
    }

    /** Asked for from the state machine's thread; carried out by the audio thread at
     *  its next chunk. Until 2026-10-22 the buffers were cleared here directly while
     *  processChunk could be mid-way through them on the audio thread; the speech gate's
     *  carry buffer then overran, the error handler switched the gate off for the rest
     *  of the run, and the detector was back on the -46 dBFS gate (three times on
     *  10-20, twenty minutes on 10-21). */
    @Volatile private var detectorResetPending = false
    private fun resetDetector() { detectorResetPending = true }
    private fun applyDetectorReset() {
        melBuffer.clear(); embBuffer.clear()
        consecutiveHighScores = 0
        cooldownRemaining = COOLDOWN_CHUNKS   // don't re-trigger on the tail of a reply
        resetVad()
    }

    // ── public API: the ways into a turn ──────────────────────────────────────

    /**
     * Feed the microphone to [d] until it finishes. [ownsTurn]: the caller runs a
     * whole turn (chime, answer, speech) and calls [endTurn] when it is over; false
     * (the app's mic button): the listener comes back by itself when the dictation
     * ends. False if the service is off or paused in a way that refuses it — the
     * caller then opens its own stream (see ZynkAssistantSession, VoskBridge).
     */
    fun dictate(d: Dictation, ownsTurn: Boolean): Boolean {
        synchronized(this) {
            dictation?.cancel()
            dictation = d
            val sinceChime = System.currentTimeMillis() - chimeEndedAt
            if (sinceChime < CHIME_SETTLE_MS) d.skipSamples = (CHIME_SETTLE_MS - sinceChime) * MicStream.SAMPLE_RATE / 1000
            d.onDone = {
                // On the finishing thread, before the listener hears the result, so the
                // owner's endTurn() finds the state it expects.
                if (dictation === d) { dictation = null; apply(MicState.Event.DictationEnded) }
            }
            if (!apply(MicState.Event.DictationStarted(ownsTurn))) { dictation = null; d.onDone = null; return false }
            return true
        }
    }

    /** A turn that starts without a dictation (a spoken confirmation, a reply to a
     *  page question). True if this call opened it; the caller then calls [endTurn]. */
    fun beginTurn(): Boolean = apply(MicState.Event.TurnBegun)

    /** off / loading / listening / dictating / turn / paused, for the Voice page's status line. */
    fun stateName(): String = mic.state.name.lowercase()

    /** The turn is over: back to listening (or paused, if another app records). */
    fun endTurn() { apply(MicState.Event.TurnEnded) }

    // ── models ────────────────────────────────────────────────────────────────

    private fun loadModels(modelDir: String, generation: Int) {
        try {
            // Sessions are built into locals first and installed under the lock at the
            // end, so a page-off that arrives meanwhile cannot pull them out from under
            // this thread (KI-097).
            val env = OrtEnvironment.getEnvironment()
            val dir = File(modelDir)
            // One worker thread, no spin-waiting. With the defaults ONNX Runtime opened a
            // pool the size of the phone and its workers busy-waited between runs: three
            // threads at a third of a core each with the phone idle, 18.5 h of CPU in
            // 11.5 h on battery on the Pixel 10 Pro XL (2026-10-26). The models are
            // small enough that one thread runs them in time.
            fun opts() = OrtSession.SessionOptions().apply {
                setIntraOpNumThreads(1)
                setInterOpNumThreads(1)
                addConfigEntry("session.intra_op.allow_spinning", "0")
                addConfigEntry("session.inter_op.allow_spinning", "0")
            }
            val mel = env.createSession(File(dir, "melspectrogram.onnx").absolutePath, opts())
            val emb = env.createSession(File(dir, "embedding_model.onnx").absolutePath, opts())
            val kws = env.createSession(File(dir, "hey_zynk.onnx").absolutePath, opts())
            var vad: OrtSession? = null
            val vadFile = File(dir, "silero_vad.onnx")
            if (vadFile.isFile) {
                try {
                    val v = env.createSession(vadFile.absolutePath, opts())
                    vad = v
                    WakeLog.i(TAG, "Speech gate loaded (Silero VAD, inputs ${v.inputNames})")
                } catch (e: Exception) { WakeLog.w(TAG, "Speech gate unavailable, running without it: ${e.message}") }
            } else WakeLog.w(TAG, "Speech gate unavailable: silero_vad.onnx not in $modelDir")
            val installed = synchronized(modelLock) {
                if (generation != loadGeneration) false else {
                    ortEnv = env
                    melSession = mel; embSession = emb; kwsSession = kws; vadSession = vad
                    loadedModelDir = modelDir
                    true
                }
            }
            if (!installed) {
                mel.close(); emb.close(); kws.close(); vad?.close()
                WakeLog.i(TAG, "Model load abandoned: the service was stopped while the models were loading")
                return
            }
            WakeLog.i(TAG, "ONNX models loaded. mel inputs: ${mel.inputNames}, emb inputs: ${emb.inputNames}, kws inputs: ${kws.inputNames}")
            events.execute { apply(MicState.Event.ModelsLoaded) }
            trainVerifierInBackground()
            // Once per start, a little later: the lead-in numbers of the stored clips (KI-190).
            Thread { try { Thread.sleep(8_000) } catch (_: InterruptedException) {}; WakeVerifierTrainer.logLeadInOfStoredClips(this) }.start()
        } catch (e: Exception) {
            WakeLog.e(TAG, "Failed to load ONNX models: ${e.javaClass.simpleName}: ${e.message}")
            events.execute { apply(MicState.Event.ModelsFailed) }
            stopSelf()
        }
    }

    private fun unloadModels() {
        synchronized(modelLock) {
            loadGeneration++   // any load still in flight will see this and discard its result
            melSession?.close(); melSession = null
            embSession?.close(); embSession = null
            kwsSession?.close(); kwsSession = null
            vadSession?.close(); vadSession = null
            ortEnv = null   // OrtEnvironment.getEnvironment() is a process-wide singleton; not closed here
            loadedModelDir = null
        }
        melBuffer.clear()
        embBuffer.clear()
        consecutiveHighScores = 0
    }

    /** Siri-style ongoing learning: retrain the personal verifier from the labelled
     *  clips when enough new ones have arrived (WakeVerifierTrainer decides), then
     *  pick the new profile up. Runs at service start and after every answered turn. */
    /** The teaching session reached its target: train, and either finish ("done": the profile
     *  enforces) or ask for ENROLL_MORE more clips on top of the ones held (2026-12-05; until
     *  then a profile below the bar ended the session and the next attempt wiped the clips). */
    private fun finishEnrollmentInBackground(count: Int) {
        enrollTraining = true
        val generation = enrollGeneration
        Thread {
            try {
                Thread.sleep(2000)   // the last clip is still being written
                WakeVerifierTrainer.trainIfDue(this, loadedModelDir)
                verifierStamp = -1L   // reload the file whatever the trainer decided
                synchronized(enrollLock) {
                    if (generation == enrollGeneration) {
                        val v = currentVerifier()
                        if (v != null && v.enforcesOn(this)) {
                            enrollMarker(this).writeText("done\n")
                            WakeLog.i(TAG, "Enrollment complete: $count clips; the voice profile enforces here")
                        } else {
                            enrollMarker(this).writeText("active ${count + ENROLL_MORE}\n")
                            WakeVerifierTrainer.resetPreview()
                            WakeLog.i(TAG, "Enrollment goes on: the profile from $count clips is below the bar; asking for $ENROLL_MORE more")
                        }
                    }
                }
            } catch (e: Exception) { WakeLog.w(TAG, "Enrollment training: ${e.message}") } finally {
                synchronized(enrollLock) { if (generation != enrollGeneration) dropStaleRound(count) }
                enrollTraining = false; refreshListeningNotification()
            }
        }.start()
    }

    /** Start over was pressed while a round was being checked (2027-01-02): the clips that
     *  round was built from are gone, so whatever it wrote goes too, and the new teaching
     *  stands as it began. Also when the check itself failed because its clips went. */
    private fun dropStaleRound(count: Int) {
        try {
            val models = File(filesDir, "zynkbot/wake-word-models")
            File(models, "hey_zynk_verifier.json").delete(); File(models, "verifier_training.json").delete()
            WakeVerifierTrainer.resetPreview()
            verifierStamp = -1L
            verifier = null
            WakeLog.i(TAG, "Enrollment check dropped: a new teaching began while $count clips were being checked")
        } catch (e: Exception) { WakeLog.w(TAG, "Enrollment check dropped: ${e.message}") }
    }

    /** The standing notification (2027-01-02). While a teaching is unfinished "Hey Zynk"
     *  counts only with the Voice page open and is otherwise ignored without a sign, so the
     *  notification says that the teaching is not finished, with the count, and a tap opens
     *  the Voice page. It is the one notification the service always has, changed in place:
     *  nothing is posted for a single try (a phone left mid-teaching ignored 112 in under
     *  three hours; Matt: "I don't want the app to be annoying"). */
    private fun listeningNotification(countNow: Int? = null): android.app.Notification {
        val b = NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("Zynkbot")
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
        if (enrollmentState(this) == "active") {
            val n = countNow ?: try { clipStats(this).getInt("real") } catch (_: Exception) { 0 }
            val text = WakeVerifierTrainer.teachingNotice(n, enrollTarget(this))
            val open = Intent(this, MainActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT)
                putExtra("open_voice_page", true)
            }
            b.setContentText(text).setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setContentIntent(android.app.PendingIntent.getActivity(
                    this, NOTIFICATION_ID, open,
                    android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE))
        } else {
            b.setContentText("Listening for \"Hey Zynk\"")
        }
        return b.build()
    }

    /** Put the standing notification's words in step with the teaching. Only once the
     *  service is in the foreground: before that there is no notification to change. */
    private fun refreshListeningNotification(countNow: Int? = null) {
        if (!isForegrounded) return
        try {
            getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, listeningNotification(countNow))
        } catch (e: Exception) { WakeLog.w(TAG, "Listening notification: ${e.message}") }
    }

    private fun trainVerifierInBackground(delayMs: Long = 0) {
        Thread {
            try {
                if (delayMs > 0) Thread.sleep(delayMs)
                if (WakeVerifierTrainer.trainIfDue(this, loadedModelDir)) currentVerifier()
            } catch (e: Exception) { WakeLog.w(TAG, "Verifier training: ${e.message}") }
        }.start()
    }

    private fun processChunk(pcm16: ShortArray) {
        if (detectorResetPending) { detectorResetPending = false; applyDetectorReset() }
        val env = ortEnv ?: return
        val mel = melSession ?: return
        val emb = embSession ?: return
        val kws = kwsSession ?: return

        // Keep the trailing ~2 s regardless of cooldown, so a clip always ends with
        // the chunk that fired.
        recentChunks.addLast(pcm16.copyOf())
        while (recentChunks.size > TRIGGER_CLIP_CHUNKS) recentChunks.removeFirst()

        if (cooldownRemaining > 0) { cooldownRemaining--; return }

        // Quiet room: count, and skip the models once the quiet has lasted 2 s.
        quietTotal++
        if (chunkLevelDb(pcm16) < COMPUTE_GATE_DB) quietRun++ else quietRun = 0
        if (quietTotal % QUIET_STATS_EVERY_CHUNKS == 0L) {
            WakeLog.i(TAG, "Quiet-skip: %d of %d chunks skipped in the last ~5 min (%.0f%%); no-voice skip: %d".format(
                quietSkipped, QUIET_STATS_EVERY_CHUNKS, 100.0 * quietSkipped / QUIET_STATS_EVERY_CHUNKS, vadSkipped))
            quietSkipped = 0; vadSkipped = 0
        }
        if (quietRun > QUIET_SKIP_AFTER) { quietSkipped++; return }

        try {
            val audioFloat = FloatArray(CHUNK_SAMPLES) { pcm16[it].toFloat() / 32768f }

            // Speech gate, first stage: sound but no human voice for 2 s (a fan, a hum,
            // music without singing) — the wake models are not run at all.
            vadSession?.let { vad ->
                try { runVad(env, vad, audioFloat); vadFailures = 0 } catch (e: Exception) {
                    // Recover: start the gate's state over and carry on. Only a gate that
                    // keeps failing is switched off (it was switched off on the first error
                    // until 2026-10-22, and then stayed off for the rest of the run).
                    vadFailures++; resetVad()
                    if (vadFailures >= VAD_MAX_FAILURES) { WakeLog.w(TAG, "Speech gate failed $vadFailures times in a row, disabling it: ${e.message}"); vadSession = null }
                    else WakeLog.w(TAG, "Speech gate error ($vadFailures), reset and carrying on: ${e.message}")
                }
                if (vadSession != null && vadFramesSinceSpeech > VAD_SKIP_AFTER_FRAMES) { vadSkipped++; return }
            }

            val melOut = runModel(env, mel, audioFloat, longArrayOf(1, CHUNK_SAMPLES.toLong()))
            for (f in 0 until MEL_FRAMES_PER_CHUNK) {
                // NOTE on features (2026-09-05): openWakeWord's reference pipeline applies
                // mel/10 + 2 here. Our classifier (hey_zynk.onnx) was trained WITHOUT it
                // (wake-word-training/train_hey_zynk.py), and enabling it on the phone
                // made the classifier saturate on any loud nearby speech (three false
                // fires in twenty seconds of ordinary talking, Pixel, build23). So the
                // phone matches the training features, un-normalized, until the classifier
                // is retrained on the reference features. Do not add the transform here
                // without retraining.
                val frame = FloatArray(MEL_BINS) { melOut[f * MEL_BINS + it] }
                melBuffer.addLast(frame)
            }
            while (melBuffer.size > MEL_WINDOW) melBuffer.removeFirst()
            if (melBuffer.size < MEL_WINDOW) return

            val flatMel = FloatArray(MEL_WINDOW * MEL_BINS)
            melBuffer.forEachIndexed { i, frame -> frame.copyInto(flatMel, i * MEL_BINS) }
            val embOut = runModel(env, emb, flatMel, longArrayOf(1, MEL_WINDOW.toLong(), MEL_BINS.toLong(), 1L))
            embBuffer.addLast(embOut)
            while (embBuffer.size > EMB_WINDOW) embBuffer.removeFirst()
            if (embBuffer.size < EMB_WINDOW) return

            val flatEmb = FloatArray(EMB_WINDOW * EMB_SIZE)
            embBuffer.forEachIndexed { i, e -> e.copyInto(flatEmb, i * EMB_SIZE) }
            val prob = runModel(env, kws, flatEmb, longArrayOf(1, EMB_WINDOW.toLong(), EMB_SIZE.toLong()))

            val score = prob.firstOrNull() ?: return
            recentScores.addLast(score)
            while (recentScores.size > TRIGGER_CLIP_CHUNKS) recentScores.removeFirst()
            val strict = System.currentTimeMillis() < strictUntil
            val needHits = if (strict) STRICT_HITS else 2
            val needScore = if (strict) STRICT_SCORE else threshold
            if (score > needScore) {
                consecutiveHighScores++
                WakeLog.d(TAG, "High score: $score (consecutive=$consecutiveHighScores, need=$needHits${if (strict) ", strict" else ""})")
                if (consecutiveHighScores >= needHits) {
                    val level = recentLevelDb()
                    // The −46 dBFS quiet gate (2026-09-08, against firings on near-silent audio)
                    // threw away two real wakes at 0.99 on 2026-10-19 (−51.6 and −56.5 dBFS: a
                    // normal voice from across a quiet room). With the speech gate loaded, "was
                    // there a voice" is its job, and the level only has to rule out true silence.
                    val quietGate = if (strict) STRICT_GATE_DB else if (vadSession != null) -65.0 else SILENCE_GATE_DB
                    if (level < quietGate) {
                        WakeLog.i(TAG, "Detection ignored: audio too quiet (%.1f dBFS, score=%.3f)".format(level, score))
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    val pooled = WakeVerifier.pooledFeatures(flatEmb, EMB_WINDOW, EMB_SIZE)
                    // Playback: the phone itself had a player running in the last second (a
                    // notification tone, an app's "boing", a video). Until 2026-11-22 that ended
                    // the detection here and filed the clip as "not the owner" for the voice
                    // profile's training. On the OnePlus the live wallpaper's silent video
                    // player counts as playback whenever the home or lock screen shows, so
                    // every real "Hey Zynk" said at the home screen was dropped and 248 of
                    // Matt's own were labelled false since the 11-11 reset (KI-111). The voice
                    // profile is the judge of "speaker or owner" and is enforced before anything
                    // answers, so playback now only keeps a clip from being saved as a real one
                    // while the voice is being taught; otherwise it is noted and the detection
                    // goes on to the profile. Our own timer ringing is not foreign audio: the
                    // whole point is to say "Hey Zynk" over it (the echo canceller carries the rest).
                    val playing = playbackRecently() && !ZynkTimer.ringing
                    val enrolling = enrollmentState(this)
                    if (playing && enrolling == "active") {
                        WakeLog.i(TAG, "Teaching wake ignored: this phone was playing audio (score=%.3f)".format(Locale.US, score))
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    // Speech gate, second stage: the sound scored like "Hey Zynk" but no frame
                    // in the last ~2 s had a human voice in it.
                    val voice = if (vadSession != null) vadRecentMax() else -1f
                    if (vadSession != null && voice < VAD_SPEECH) {
                        WakeLog.i(TAG, "Detection ignored: no voice in the last 2 s (vad=%.2f, score=%.3f)".format(voice, score))
                        saveTriggerClip(score, pooled, label = false, falseWhy = "silence")
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    // Voice enrollment: the owner is saying the wake word on purpose. Save it as
                    // a real clip, chime, and stop there: no turn, and no verifier (there may
                    // not be one yet). At ENROLL_CLIPS the profile trains.
                    if (enrolling == "active" && !cardIsOpen()) {
                        WakeLog.i(TAG, "Teaching wake ignored: the Voice page is not open (score=%.3f)".format(Locale.US, score))
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    if (enrolling == "active") {
                        if (enrollTraining) {
                            // The profile from the clips so far is being built; this one would
                            // only retrigger the build. Chime nothing; the page says "checking".
                            consecutiveHighScores = 0; cooldownRemaining = COOLDOWN_CHUNKS / 2; embBuffer.clear(); return
                        }
                        val target = enrollTarget(this)
                        val n = clipStats(this).getInt("real") + 1
                        WakeLog.i(TAG, "Enrollment wake $n of $target (score=%.3f, level=%.1f dBFS, vad=%.2f)".format(Locale.US, score, level, voice))
                        saveTriggerClip(score, pooled, label = true)
                        refreshListeningNotification(n)
                        Thread { playTone(R.raw.wake_chime) }.start()
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2   // ~2 s: the chime and the tail of this one cannot count twice
                        embBuffer.clear()
                        if (n >= target) {
                            WakeLog.i(TAG, "Enrollment: $n clips in; training the voice profile")
                            finishEnrollmentInBackground(n)
                        }
                        return
                    }
                    val v = currentVerifier()
                    val vScore = v?.score(flatEmb, EMB_WINDOW, EMB_SIZE) ?: -1f
                    val enforcing = v != null && v.enforcesOn(this)
                    if (!enforcing) {
                        // No voice on file, or one that did not test well enough: the wake
                        // word answers nothing (2026-11-03). The Voice page says so and offers
                        // teaching; nothing is saved, because nothing could label it.
                        WakeLog.i(TAG, "Detection ignored: no voice profile enforces here yet (score=$score, verifier=%.3f)".format(Locale.US, vScore))
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    val wouldReject = v != null && vScore >= 0f && vScore <= v.threshold
                    // The profile the older rules left in use, if one was kept: what it would
                    // have said about this same sound, and its own line (KI-158).
                    val old = oldProfile()
                    val oldNote = if (old == null) "" else " old=%.3f/%.2f".format(Locale.US, old.score(flatEmb, EMB_WINDOW, EMB_SIZE), old.threshold)
                    // How the sound ran up to this detection (KI-190): logged with every one,
                    // and used below where a turn would start.
                    val li = WakeVerifierTrainer.leadIn(recentChunks.toList())
                    val leadNote = if (li == null) "" else " run=%.2f pause=%.2f lead=%.2f".format(Locale.US, li.run, li.pause, li.lead)
                    WakeLog.i(TAG, "Wake word detected! score=$score threshold=$threshold level=%.1f dBFS vad=%.2f verifier=%.3f%s%s%s%s".format(
                        level, voice, vScore, oldNote, leadNote, if (strict) " (strict mode)" else "", if (playing) " (playback active)" else ""))
                    if (wouldReject) {
                        WakeLog.i(TAG, "Detection ignored: verifier says not the owner (%.3f <= %.2f)".format(vScore, v!!.threshold))
                        // "Surely not the owner" is the score's word only for a profile that has
                        // heard enough of the owner to say so; and with the screen on and the
                        // phone silent, whoever holds it is asked instead of guessed at.
                        val young = WakeVerifierTrainer.trainedOnRealClips(this) < AUTO_FALSE_MIN_REAL_CLIPS
                        val surelyNot = vScore < AUTO_FALSE_MAX_SCORE && !young
                        val inDoubt = WakeVerifierTrainer.askAboutRejection(vScore, young, System.currentTimeMillis(), confirmQuietUntil)
                        if (!inDoubt) WakeLog.i(TAG, "Not asking \"Was that you?\": %s".format(if (young) "quiet after a No or an unanswered card" else "the profile is not in doubt"))
                        val ask = !playing && inDoubt && canAskWasThatYou()
                        val autoFalse = surelyNot && !ask
                        saveTriggerClip(score, pooled, label = if (autoFalse) false else null, rejected = !autoFalse, ask = ask, sure = surelyNot)
                        if (autoFalse) trainVerifierInBackground(delayMs = 5_000)   // retrains only once enough new negatives have arrived
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    // In the middle of talking (KI-190). Said to the phone, "Hey Zynk" is a short
                    // phrase after a pause; the owner's own running speech passed the voice
                    // profile 15 to 25 times a day, and each pass opened the microphone to the
                    // dictation in use. A detection that ends a longer unbroken stretch of sound
                    // than this phone's line is ignored. Not while this phone is playing or a
                    // timer rings: that sound is not the owner talking. The line is fitted to
                    // this phone's own real wakes, and not used where they do not fit it
                    // (WakeVerifierTrainer.midSpeechLineFor). The clip is kept unlabeled and
                    // tied to no turn, so it teaches the profile nothing either way.
                    if (li != null && !playing && !ZynkTimer.ringing && WakeVerifierTrainer.midSpeech(li)) {
                        WakeLog.i(TAG, "Detection ignored: in the middle of talking (run=%.2f s, lead=%.2f, verifier=%.3f, line=%.2f s)".format(Locale.US, li.run, li.lead, vScore, WakeVerifierTrainer.midSpeechLine.run))
                        midSpeechIgnoredAt = System.currentTimeMillis(); midSpeechIgnoredRun = li.run
                        saveTriggerClip(score, pooled, turn = false)
                        consecutiveHighScores = 0
                        cooldownRemaining = COOLDOWN_CHUNKS / 2
                        embBuffer.clear()
                        return
                    }
                    lastVerifierScore = vScore
                    saveTriggerClip(score, pooled)
                    consecutiveHighScores = 0
                    cooldownRemaining = COOLDOWN_CHUNKS
                    embBuffer.clear()
                    // What the rule costs, in the owner's own use: a wake that passes soon after
                    // one the rule ignored is most likely the same "Hey Zynk" said twice.
                    val sinceIgnored = System.currentTimeMillis() - midSpeechIgnoredAt
                    if (midSpeechIgnoredAt > 0L && sinceIgnored <= MID_SPEECH_RETRY_MS) {
                        WakeLog.i(TAG, "A wake passed %.1f s after one ignored as in the middle of talking (run %.2f s then, %s now)".format(
                            Locale.US, sinceIgnored / 1000f, midSpeechIgnoredRun, if (li == null) "not measured" else "%.2f s".format(Locale.US, li.run)))
                        midSpeechIgnoredAt = 0L
                    }

                    // Every trigger takes the native path, whether or not the app is on
                    // screen (since 2026-09-07; the in-app flow is gone).
                    onWake()
                }
            } else {
                consecutiveHighScores = 0
            }
        } catch (e: Exception) {
            WakeLog.e(TAG, "Inference error: ${e.message}")
        }
    }

    // ── Other apps' recordings ───────────────────────────────────────────────

    private fun registerRecordingWatch() {
        if (recordingCallback != null) return
        try {
            val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
            val cb = object : AudioManager.AudioRecordingCallback() {
                override fun onRecordingConfigChanged(configs: MutableList<AudioRecordingConfiguration>) {
                    onRecordingsChanged(configs)
                }
            }
            am.registerAudioRecordingCallback(cb, Handler(Looper.getMainLooper()))
            recordingCallback = cb
            onRecordingsChanged(am.activeRecordingConfigurations)
        } catch (e: Exception) {
            WakeLog.w(TAG, "Recording watch unavailable: ${e.message}")
        }
    }

    private fun unregisterRecordingWatch() {
        val cb = recordingCallback ?: return
        recordingCallback = null
        try { (getSystemService(Context.AUDIO_SERVICE) as AudioManager).unregisterAudioRecordingCallback(cb) } catch (_: Exception) {}
    }

    /** Anything recording that is not our one stream is another app (or the page's
     *  own WebView recorder, which is as good as one). The event goes through the
     *  state machine like every other. */
    private fun onRecordingsChanged(configs: List<AudioRecordingConfiguration>) {
        val mine = stream.sessionId
        val others = configs.filter { it.clientAudioSessionId != mine }
        if (others.isNotEmpty() && !otherRecording) {
            val what = others.joinToString { "src=${it.clientAudioSource}/session=${it.clientAudioSessionId}" }
            WakeLog.i(TAG, "Another recording is active ($what)")
            otherRecording = true
            events.execute { updateForeign() }
        } else if (others.isEmpty() && otherRecording) {
            WakeLog.i(TAG, "Other recording ended")
            otherRecording = false
            events.execute { updateForeign() }
        }
    }

    /** The one "someone else has the microphone" condition the state machine knows,
     *  from the two sources: an event only on an edge, so a call and a recording that
     *  overlap cannot reopen the stream while one of them is still going. */
    private fun updateForeign() {
        val want = otherRecording || inCall
        if (want && !mic.foreignActive) apply(MicState.Event.ForeignStarted)
        else if (!want && mic.foreignActive) apply(MicState.Event.ForeignEnded)
    }

    // ── Phone calls ──────────────────────────────────────────────────────────
    // Android gives the microphone to a call. A stream we already hold gets silence for
    // the call's length and, on the Pixel 10 (2026-11-17, KI-109), for the seventeen
    // minutes after it: the listener skipped 3750 of 3750 chunks as quiet until the
    // stream was closed and opened again. A call is not a recording, so the recording
    // watch never fired. The audio mode says when a call starts and ends; a call is
    // treated exactly like another app's recording: stream closed, models kept, a fresh
    // stream when the mode is normal again.

    private var modeListener: AudioManager.OnModeChangedListener? = null
    private val callHandler = Handler(Looper.getMainLooper())
    @Volatile private var callEndPending = false   // the grace after a call is running

    /** A cellular call, a VoIP call, call screening or a redirected call. Ringing is not
     *  a call: the microphone is still ours while the phone rings. */
    private fun isCallMode(mode: Int): Boolean =
        mode == AudioManager.MODE_IN_CALL || mode == AudioManager.MODE_IN_COMMUNICATION ||
        mode == AudioManager.MODE_CALL_SCREENING || mode == AudioManager.MODE_CALL_REDIRECT ||
        mode == AudioManager.MODE_COMMUNICATION_REDIRECT

    private fun registerCallWatch() {
        val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && modeListener == null) {
            try {
                val l = AudioManager.OnModeChangedListener { mode -> onAudioMode(mode) }
                am.addOnModeChangedListener(mainExecutor, l)
                modeListener = l
            } catch (e: Exception) { WakeLog.w(TAG, "Call watch unavailable: ${e.message}") }
        }
        onAudioMode(am.mode)
    }

    private fun unregisterCallWatch() {
        callHandler.removeCallbacks(callEnded)
        callEndPending = false
        val l = modeListener ?: return
        modeListener = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            try { (getSystemService(Context.AUDIO_SERVICE) as AudioManager).removeOnModeChangedListener(l) } catch (_: Exception) {}
        }
    }

    private fun onAudioMode(mode: Int) {
        val call = isCallMode(mode)
        callHandler.removeCallbacks(callEnded)
        callEndPending = false
        if (call && !inCall) {
            inCall = true
            WakeLog.i(TAG, "Phone call started (audio mode $mode)")
            events.execute { updateForeign() }
        } else if (!call && inCall) {
            // The mode goes normal a moment before the call lets go of the microphone;
            // a stream opened at once can be the silent one again.
            callEndPending = true
            callHandler.postDelayed(callEnded, CALL_END_GRACE_MS)
        }
    }

    private val callEnded = Runnable {
        callEndPending = false
        val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        if (isCallMode(am.mode)) return@Runnable
        if (!inCall) return@Runnable
        inCall = false
        WakeLog.i(TAG, "Phone call ended")
        events.execute { updateForeign() }
    }

    // ── Trigger clips ────────────────────────────────────────────────────────

    /** Save the audio that fired the wake word (the last ~2 s, ending with the chunk
     *  that fired) as 16 kHz mono WAV under files/zynkbot/wake_triggers/, newest
     *  TRIGGER_CLIPS_KEPT kept. Pull with run-as (debug builds) to hear exactly what the
     *  model took for "Hey Zynk"; false triggers become training negatives if the model
     *  is retrained. Called on the audio thread; the file write happens off it. */
    /** `pooled`: the 192 verifier features at the fire point, saved as <stem>.feat for the
     *  on-phone trainer. `label`: when the service already knows the outcome (a gate
     *  rejected it) the label is written here, in the same thread as the clip, so the
     *  later "how did the turn end" report cannot race it. */
    private fun saveTriggerClip(score: Float, pooled: FloatArray? = null, label: Boolean? = null, rejected: Boolean = false,
                                ask: Boolean = false, sure: Boolean = false, falseWhy: String = "auto", turn: Boolean = true) {
        val snapshot = recentChunks.toList()
        val scoreSnap = recentScores.toList()
        if (snapshot.isEmpty()) return
        Thread {
            try {
                val dir = File(filesDir, "zynkbot/wake_triggers").apply { mkdirs() }
                val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
                val file = File(dir, "$stamp-${"%.3f".format(Locale.US, score)}.wav")
                val stem = file.name.removeSuffix(".wav")
                if (label == null && turn) lastClipStem = stem   // a gated-out clip is not "the newest turn"
                if (rejected) { lastRejectedStem = stem; lastRejectedAt = System.currentTimeMillis(); lastRejectedSure = sure }
                if (pooled != null) WakeVerifierTrainer.saveFeatures(this, stem, pooled)
                // `ask` and `sure` come with `rejected`. A sure clip the owner could not be
                // asked about after all is labelled as it would have been.
                if (ask && !askWasThatYou() && sure) { lastRejectedSure = false; lastRejectedStem = null; labelFalse(stem, "the question could not be shown") }
                // "false auto": the profile was sure; "false silence": no voice in the audio.
                // Both are the app's own guess (WakeVerifierTrainer.FALSE_SAID is the other kind).
                if (label != null) File(dir, "$stem.${if (label) "real" else "false"}").writeText(if (label) "real\n" else "false $falseWhy\n")
                val dataBytes = snapshot.sumOf { it.size } * 2
                FileOutputStream(file).use { out ->
                    out.write(wavHeader(dataBytes, 16000))
                    val buf = java.nio.ByteBuffer.allocate(dataBytes).order(java.nio.ByteOrder.LITTLE_ENDIAN)
                    for (c in snapshot) for (sample in c) buf.putShort(sample)
                    out.write(buf.array())
                }
                // Per-chunk scores next to the clip (one per line, oldest first).
                File(dir, file.name.removeSuffix(".wav") + ".scores.txt")
                    .writeText(scoreSnap.joinToString("\n") { "%.4f".format(Locale.US, it) })
                // A clip labelled real is training data and is never pruned by age alone —
                // only the unlabelled/false pool is trimmed to the cap. Before this, heavy
                // false-trigger churn (background noise, a video playing) could push the
                // total past the cap and delete an older *real* clip along with it, so the
                // "Send my wake-word clips" count went backwards even with frequent real use
                // (Matt, 2026-09-21: 12 real clips over 12 hours' use, dropped to 11).
                val allWavs = dir.listFiles { f -> f.name.endsWith(".wav") }?.toList() ?: emptyList()
                val keepCount = if (currentVerifier()?.enforcesOn(this) == true) TRIGGER_CLIPS_KEPT else TRIGGER_CLIPS_KEPT_UNVERIFIED
                val (real, rest) = allWavs.partition { File(dir, it.name.removeSuffix(".wav") + ".real").exists() }
                rest.sortedByDescending { it.name }
                    .drop(keepCount)
                    .forEach {
                        // The audio and the score trace go; a labelled clip's features and
                        // label (about 2 KB) stay, so the training set only ever grows and a
                        // retrain never trades last week's negatives for today's (Matt,
                        // 2026-10-20). An unlabelled clip is no training material: all of it goes.
                        val stem = it.name.removeSuffix(".wav"); it.delete(); File(dir, "$stem.scores.txt").delete()
                        if (!File(dir, "$stem.false").exists()) File(dir, "$stem.feat").delete()
                    }
                WakeLog.i(TAG, "Trigger clip saved: ${file.name}")
            } catch (e: Exception) {
                WakeLog.w(TAG, "Trigger clip not saved: ${e.message}")
            }
        }.start()
    }

    private fun wavHeader(dataBytes: Int, sampleRate: Int): ByteArray {
        val b = java.nio.ByteBuffer.allocate(44).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        b.put("RIFF".toByteArray()); b.putInt(36 + dataBytes); b.put("WAVE".toByteArray())
        b.put("fmt ".toByteArray()); b.putInt(16); b.putShort(1); b.putShort(1)
        b.putInt(sampleRate); b.putInt(sampleRate * 2); b.putShort(2); b.putShort(16)
        b.put("data".toByteArray()); b.putInt(dataBytes)
        return b.array()
    }

    // ── A wake ────────────────────────────────────────────────────────────────

    /** The detector fired (audio thread). The turn runs on its own thread: chime, then
     *  the assistant session if the system has bound it, else a notice that hands-free needs setup. */
    private fun onWake() {
        WakeLog.i(TAG, "Wake word — starting a turn")
        if (ZynkTimer.ringing) ZynkTimer.stopRinging(this)   // any wake silences a ringing timer
        // Release the indefinite audio-loop wake lock; detection lock covers the next 25s.
        releaseAudioWakeLock()
        val pm = getSystemService(PowerManager::class.java)
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "zynkbot:screen_off_wake")
        wakeLock?.acquire(25_000L)

        Thread {
            // Not listening any more by the time this thread runs (paused, turned off): no turn.
            if (!apply(MicState.Event.Wake)) { releaseWakeLock(); return@Thread }
            playTone(R.raw.wake_chime)   // the stream stays open; chunks are dropped meanwhile
            chimeEndedAt = System.currentTimeMillis()

            // Preferred path: hand the turn to the assistant session (the OS-blessed
            // route — no Activity, no WebView, no notification). Only possible while
            // Zynkbot holds the digital-assistant role and the system has bound the
            // service; otherwise the turn ends with a notice.
            val assistant = ZynkAssistantService.instance
            if (assistant != null && assistant.triggerSession()) {
                WakeLog.i(TAG, "Wake word handed off to the assistant session")
                // The 25s detection lock is too short for dictation + network + TTS.
                try { wakeLock?.acquire(90_000L) } catch (_: Exception) {}
                return@Thread
            }
            // No session: say so rather than answer some other way (KI-051; the
            // in-service copy of the turn was removed 2026-11-04).
            assistantUnavailable(unbound = assistant == null)
        }.start()
    }

    /** Play one bundled sound and wait for it (≤ 2 s). Media volume: the assistant
     *  stream has no user-facing slider and sat at 5/15 on the Pixel (2026-09-08). */
    private fun playTone(resId: Int) {
        try {
            val mp = MediaPlayer()
            mp.setAudioAttributes(
                android.media.AudioAttributes.Builder()
                    .setUsage(android.media.AudioAttributes.USAGE_MEDIA)
                    .setContentType(android.media.AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
            )
            resources.openRawResourceFd(resId)?.let { afd ->
                mp.setDataSource(afd.fileDescriptor, afd.startOffset, afd.length)
                afd.close()
            }
            mp.prepare()
            val latch = CountDownLatch(1)
            mp.setOnCompletionListener { it.release(); latch.countDown() }
            mp.start()
            latch.await(2000, TimeUnit.MILLISECONDS)
        } catch (e: Exception) {
            WakeLog.w(TAG, "Tone failed: ${e.message}")
        }
    }

    /** No assistant session for this wake: the system never bound ZynkAssistantService
     *  (KI-051: the role is held but voice_interaction_service was never set) or it
     *  refused to open one. Until 2026-11-04 the service ran its own copy of the turn
     *  here (Vosk dictation, the native answer, a transcript notification), which had
     *  drifted from the session and answered differently without a trace. Now the turn
     *  ends with the closing tone, a loud log line, and one notification per service run
     *  that opens the Default-apps picker. */
    private fun assistantUnavailable(unbound: Boolean) {
        WakeLog.w(TAG, if (unbound) "Assistant service not bound (voice_interaction_service unset?) — hands-free turn dropped: Zynkbot must be the digital assistant"
                       else "Assistant session refused to open — hands-free turn dropped")
        noteOutcome(false)
        playTone(R.raw.wake_chime_close)
        if (!assistantNoticePosted) {
            assistantNoticePosted = true
            val open = Intent(this, MainActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT)
                putExtra("open_assistant_picker", true)
            }
            val pending = android.app.PendingIntent.getActivity(
                this, TRANSCRIPT_NOTIFICATION_ID, open,
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE
            )
            val text = "Zynkbot must be the phone's digital assistant to answer \"Hey Zynk\". Tap to choose it under Default apps."
            val notification = NotificationCompat.Builder(this, TRANSCRIPT_CHANNEL_ID)
                .setContentTitle("Hands-free needs setup")
                .setContentText(text)
                .setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setSmallIcon(android.R.drawable.ic_btn_speak_now)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setContentIntent(pending)
                .setAutoCancel(true)
                .build()
            getSystemService(NotificationManager::class.java).notify(TRANSCRIPT_NOTIFICATION_ID, notification)
        }
        releaseWakeLock()
        endTurn()
    }
    @Volatile private var assistantNoticePosted = false

    private fun releaseWakeLock() {
        try { if (wakeLock?.isHeld == true) wakeLock?.release() } catch (_: Exception) {}
        wakeLock = null
    }

    // ── Shared ONNX inference ────────────────────────────────────────────────

    private fun runModel(env: OrtEnvironment, session: OrtSession, data: FloatArray, shape: LongArray): FloatArray {
        val inputName = session.inputNames.iterator().next()
        val buf = FloatBuffer.allocate(data.size)
        buf.put(data); buf.rewind()
        val tensor = OnnxTensor.createTensor(env, buf, shape)
        val results = session.run(Collections.singletonMap(inputName, tensor))
        tensor.close()
        val outTensor = results[0] as OnnxTensor
        val outBuf = outTensor.floatBuffer
        val out = FloatArray(outBuf.remaining()); outBuf.get(out)
        results.close()
        return out
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(
                CHANNEL_ID, "Hey Zynk", NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Listens for the wake word in the background"
                setShowBadge(false)
            })
            // HIGH importance: a hands-free turn that could not run should be seen at once
            nm.createNotificationChannel(NotificationChannel(
                TRANSCRIPT_CHANNEL_ID, "Hands-free notices", NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "Tells you when Hey Zynk cannot answer hands-free"
                lockscreenVisibility = NotificationCompat.VISIBILITY_PUBLIC
                setShowBadge(false)
            })
        }
    }
}
