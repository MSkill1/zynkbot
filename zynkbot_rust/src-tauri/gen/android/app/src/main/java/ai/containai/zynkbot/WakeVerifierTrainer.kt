package ai.containai.zynkbot

import android.os.Build
import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.FloatBuffer
import java.text.SimpleDateFormat
import java.util.Collections
import java.util.Date
import java.util.Locale
import kotlin.math.exp
import kotlin.math.sqrt

/**
 * Trains the personal wake-word verifier on the phone (2026-10-19), the way Siri keeps
 * refining its "Hey Siri" voice profile from accepted utterances: every trigger that
 * ended in an answered question is a positive example, every one that ended in
 * nothing is a negative, and the profile is retrained as they accumulate. Nothing
 * leaves the phone.
 *
 * Features: the 192 "mean + max over the 16-embedding window" numbers the service
 * already has at the fire point (WakeVerifier.pooledFeatures), saved next to each
 * clip as <stem>.feat. Clips from before this existed get theirs computed once from
 * the saved WAV with the resident mel/embedding models (same pipeline, same numbers).
 *
 * Negatives: the phone's own `.false` clips plus a generic set shipped in the APK
 * (assets/wake-word-models/generic_negatives.json: 110 false-trigger clips — noise,
 * television, electronic sounds — collected on the developer's phones; no personal
 * voice). Measured on the desktop 2026-10-19, held out 5-fold: at the 0.5 threshold
 * the profile kept 40 of 45 of the owner's real wakes, stopped 100 of 110 noise
 * clips, and let 75% of a *second person's* "Hey Zynk" through. It is a noise and
 * TV filter, not a voice lock, and must never be described as security.
 *
 * Model: standardised logistic regression, class-balanced, L2 (C = 0.05 as the
 * desktop trainer used), full-batch gradient descent — 192 weights on ~200 rows,
 * well under a second on the phone. Threshold: the 5th percentile of the owner's own
 * training scores, clamped to [0.05, 0.5], so at least 95% of the clips it was
 * trained on pass.
 *
 * Promotion (2026-10-20): a candidate replaces the profile in use only if it is at least
 * as good, measured on clips it did not train on (five folds): its held-out pass rate on
 * the owner's wakes and stop rate on negatives may each be at most one point below the
 * current profile's, and their sum may not drop. Otherwise the current profile stays and
 * the log says so. The training set itself only grows: the service keeps every labelled
 * clip's features and label even after pruning its audio. So the profile gets better or
 * stays the same; it cannot drift.
 *
 * Enforcement is automatic (2026-10-22): a written profile names "*" as its owner, so
 * WakeVerifier enforces it wherever the file is (2026-11-03: it travels to the owner's
 * other devices by sync and by the cloud backup, and a fresh install changes the user
 * id, so a user id in the file is the wrong key), when either the profile it replaces
 * already enforced here (enforcement is never switched off by a retrain) or the
 * candidate's held-out numbers clear AUTO_ENFORCE_KEEP and AUTO_ENFORCE_STOP. Below that
 * bar the owners list is empty, the verifier only logs ("would reject"), and the wake
 * word stays off until a better profile is taught. A profile received from another
 * device carries its held-out numbers inside it and is the profile in use until this
 * phone's own candidate is at least as good.
 *
 * Noisy copies (2026-12-03, KI-069): a profile taught from clips recorded in a quiet room
 * rejected a tester's voice over highway noise (GitHub #35; it worked after he taught it
 * again in the car). Measured on the desktop (labs/wake_verifier/noise_sim.py) the
 * detector still fires in steady noise, it is the profile that says no. So every
 * labelled clip whose audio is still on the phone also trains as four copies with a
 * synthesised fan and road bed mixed in at 10 and 5 dB of speech over noise, saved once
 * as <stem>.aug.feat. Held out five-fold on the owner's clips that roughly doubled the
 * wakes kept at 5 dB (road: 29 to 37 of 45) and did not change the clean numbers. The
 * held-out test rows stay the clips' clean features, so the promotion numbers mean the
 * same thing as before. Nobody has to teach the phone in the car.
 */
object WakeVerifierTrainer {
    private const val TAG = "WakeVerifierTrainer"
    const val MIN_REAL_CLIPS = 20          // fewer positives than this: no profile yet
    const val RETRAIN_EVERY_NEW_REAL = 5   // retrain once this many new real clips have arrived
    const val RETRAIN_EVERY_NEW_FALSE = 10  // ... or this many new false ones (the room's TV, 2026-11-27)
    /** The most of the owner's clips kept (Matt, 2026-12-06). There was no limit: every accepted
     *  wake stayed for good, about 75 KB each with its audio, so a year of daily use was some
     *  200 MB and a voice from a year ago weighed as much as last week's. 200 is about 15 MB
     *  and three times what the OnePlus's 98% profile was built from. */
    const val MAX_REAL_CLIPS = 200

    /** Which of the owner's clips go when there are more than [cap]: the oldest. A clip the
     *  owner vouched for by hand (Yes on "Was that you?", or a question right after a rejected
     *  wake) is a try the profile got wrong, the most useful kind, so the newest cap/2 of
     *  those are passed over; only half, so that a phone full of old vouched-for clips still
     *  makes room for this month's voice. `clips`: stem (a timestamp, so it sorts by age) and
     *  whether it was vouched for. */
    /** A rejected wake the profile gave at least this much is one it was in doubt about. */
    const val CONFIRM_DOUBT_MIN_SCORE = 0.20f
    /** After a No, or a card nobody answered, a young profile does not ask again this long. */
    const val CONFIRM_QUIET_MS = 10 * 60_000L

    /** Whether a wake the profile rejected is worth a "Was that you?" (Matt, 2026-12-06: "the
     *  card should only show when it's in doubt"; the Pixel had shown 11 cards in six minutes
     *  for room sound it scored 0.003 to 0.05).
     *  - A score in the doubt band asks, on any profile.
     *  - Below the band a profile that has heard enough of its owner (`young` false) is
     *    believed and nothing is shown.
     *  - A young profile's low score is not believed: the Pixel's, from 20 clips, gave Matt
     *    himself 0.13 and 0.06 that morning, and asking only in the band left him unheard.
     *    So it still asks, but not again within CONFIRM_QUIET_MS of a No or of a card nobody
     *    answered: a television keeps firing, a person at the phone answers. */
    fun askAboutRejection(score: Float, young: Boolean, now: Long, quietUntil: Long): Boolean =
        score >= CONFIRM_DOUBT_MIN_SCORE || (young && now >= quietUntil)

    @JvmName("clipsToDropByAge")
    fun clipsToDrop(clips: List<Pair<String, Boolean>>, cap: Int): List<String> =
        clipsToDrop(clips.map { DropCandidate(it.first, it.second, null) }, cap)

    /** One of the owner's clips as the cap sees it: its stem (a timestamp), whether the
     *  owner vouched for it, and its pooled features (null for a clip without any). */
    class DropCandidate(val stem: String, val vouched: Boolean, val vec: FloatArray?)

    /** Which clips go past the cap (Matt, 2026-12-07: "instead of oldest go first, can the
     *  lowest ranking, I mean the ones that would be most beneficial to get rid of, go first?
     *  That way it constantly improves"). The clip most like another kept clip goes first: it
     *  adds nothing the other does not. The odd ones out stay, since those are the times the
     *  profile nearly missed the owner. Between two alike, the older goes. The newest tenth of
     *  the cap always stays (this month's voice), and the newest cap/2 vouched-for clips are
     *  passed over as before. A clip with no features counts as wholly redundant. */
    fun clipsToDrop(clips: List<DropCandidate>, cap: Int): List<String> {
        val extra = clips.size - cap
        if (extra <= 0) return emptyList()
        val vouchedKept = clips.filter { it.vouched }.map { it.stem }.sortedDescending().take(cap / 2).toSet()
        val newest = clips.map { it.stem }.sortedDescending().take(cap / 10).toSet()
        val unit = HashMap<String, FloatArray>()
        for (c in clips) { val v = c.vec ?: continue; var n = 0f; for (x in v) n += x * x; val k = if (n > 0f) 1f / Math.sqrt(n.toDouble()).toFloat() else 0f; unit[c.stem] = FloatArray(v.size) { v[it] * k } }
        val remaining = clips.map { it.stem }.toMutableSet()
        val dropped = ArrayList<String>(extra)
        repeat(extra) {
            var worst: String? = null; var worstScore = -2f
            for (stem in remaining.sorted()) {            // oldest first: a tie goes to the older
                if (stem in vouchedKept || stem in newest) continue
                val v = unit[stem]
                val score = if (v == null) 2f else {
                    var best = -1f
                    for (other in remaining) { if (other == stem) continue; val w = unit[other] ?: continue; var d = 0f; for (i in v.indices) d += v[i] * w[i]; if (d > best) best = d }
                    best
                }
                if (score > worstScore) { worstScore = score; worst = stem }
            }
            val go = worst ?: return dropped
            remaining.remove(go); dropped.add(go)
        }
        return dropped
    }
    // Held out: keep at least this share of the owner's wakes and stop at least this share of the
    // negatives, to enforce on its own. The keep bar was 90% until 2026-12-05: Matt taught the Pixel
    // three times in a day and the third profile scored 85% kept and 95% stopped, which is a working
    // profile (three of twenty wakes missed), so the bar is 17 of 20 (0.845, so that 17/20 as a float
    // is not rejected by rounding). BAR_VERSION makes every phone teach itself again once with the
    // new bar from the clips it holds, so a profile that was log-only under the old bar enforces.
    const val AUTO_ENFORCE_KEEP = 0.845f
    const val AUTO_ENFORCE_STOP = 0.9f
    const val BAR_VERSION = 1
    const val PREVIEW_FROM = 10            // clips in before the teaching page shows a running score
    private const val DIM = 96
    private const val WINDOW = 16
    private const val FEATS = DIM + DIM
    private const val MEL_WINDOW = 76
    private const val MEL_BINS = 32
    private const val CHUNK = 1280
    private const val MEL_FRAMES_PER_CHUNK = 5

    private fun clipDir(context: Context) = File(context.filesDir, "zynkbot/wake_triggers")
    private fun profileFile(context: Context) = File(context.filesDir, "zynkbot/wake-word-models/hey_zynk_verifier.json")
    private fun stateFile(context: Context) = File(context.filesDir, "zynkbot/wake-word-models/verifier_training.json")

    /** How many of the owner's clips the profile in use was built from (0 when unknown). */
    fun trainedOnRealClips(context: Context): Int =
        try { JSONObject(stateFile(context).readText()).optInt("real_clips", 0) } catch (_: Exception) { 0 }

    @Volatile private var busy = false

    /** Save the fire-point features next to a clip (called by the service right after it
     *  writes the WAV). One line of 192 numbers. */
    fun saveFeatures(context: Context, stem: String, pooled: FloatArray) {
        try {
            File(clipDir(context), "$stem.feat").writeText(pooled.joinToString(" ") { "%.5f".format(Locale.US, it) })
        } catch (e: Exception) { WakeLog.w(TAG, "Could not save features for $stem: ${e.message}") }
    }

    /** Train if there is enough new labelled material. Safe to call often; it returns at
     *  once when nothing changed, and runs the work on the calling thread (call it from a
     *  background thread). Returns true when a new profile was written. */
    fun trainIfDue(context: Context, modelDir: String?): Boolean {
        if (busy) return false
        busy = true
        try {
            val dir = clipDir(context)
            if (!dir.isDirectory) return false
            if (modelDir != null) { backfillFeatures(dir, File(modelDir)); augmentFeatures(dir, File(modelDir)) }
            val pos = ArrayList<Clip>(); val neg = ArrayList<Clip>()
            val posStems = ArrayList<String>()
            for (f in dir.listFiles { x -> x.name.endsWith(".feat") && !x.name.endsWith(".aug.feat") } ?: emptyArray()) {
                val stem = f.name.removeSuffix(".feat")
                val real = File(dir, "$stem.real").exists(); val falseL = File(dir, "$stem.false").exists()
                if (real == falseL) continue    // unlabelled, or both (KI-076): not training material
                val row = readFeat(f) ?: continue
                val clip = Clip(row, readAug(File(dir, "$stem.aug.feat")))
                if (real) { pos.add(clip); posStems.add(stem) } else neg.add(clip)
            }
            if (pos.size < MIN_REAL_CLIPS) {
                WakeLog.i(TAG, "Not training: ${pos.size} real clips with features, need $MIN_REAL_CLIPS")
                return false
            }
            val state = try { JSONObject(stateFile(context).readText()) } catch (_: Exception) { JSONObject() }
            val trainedOn = state.optInt("real_clips", 0)
            val trainedOnFalse = state.optInt("false_clips", 0)
            // A profile taught before the noisy copies existed (or with an older recipe) is
            // taught again once, whatever the clip counts.
            val recipeChanged = state.optInt("aug", 0) < AUG_VERSION || state.optInt("bar", 0) < BAR_VERSION
            if (profileFile(context).isFile && !recipeChanged && pos.size < trainedOn + RETRAIN_EVERY_NEW_REAL && neg.size < trainedOnFalse + RETRAIN_EVERY_NEW_FALSE) return false

            // A training is due. Past the cap the oldest clips go first, all of each (audio,
            // features, label), so the count this training records is the cap again and five
            // more wakes bring the next one.
            val candidates = posStems.mapIndexed { i, stem -> DropCandidate(stem, try { File(dir, "$stem.real").readText().contains("confirmed") } catch (_: Exception) { false }, pos[i].clean) }
            val drop = clipsToDrop(candidates, MAX_REAL_CLIPS).toSet()
            if (drop.isNotEmpty()) {
                for (i in posStems.indices.reversed()) if (posStems[i] in drop) { pos.removeAt(i); posStems.removeAt(i) }
                for (stem in drop) for (ext in listOf("wav", "scores.txt", "feat", "aug.feat", "real")) File(dir, "$stem.$ext").delete()
                WakeLog.i(TAG, "Dropped ${drop.size} of the owner's clips, the ones most like another; ${pos.size} kept (the cap is $MAX_REAL_CLIPS)")
            }

            val generic = loadGenericNegatives(context).map { Clip(it, emptyList()) }
            val negAll = ArrayList<Clip>(neg.size + generic.size).apply { addAll(neg); addAll(generic) }
            if (negAll.isEmpty()) { WakeLog.w(TAG, "Not training: no negatives"); return false }
            val t0 = System.currentTimeMillis()
            val posRows = pos.flatMap { it.rows }; val negRows = negAll.flatMap { it.rows }
            val augRows = (posRows.size - pos.size) + (negRows.size - negAll.size)
            val model = fit(posRows, negRows)
            val ownScores = posRows.map { model.score(it) }.sorted()
            val p5 = ownScores[((ownScores.size - 1) * 0.05).toInt()]
            val threshold = p5.coerceIn(0.05f, 0.5f)
            val stopped = negRows.count { model.score(it) < threshold }
            val stamp = SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.US).format(Date())

            // Promote only on improvement: held-out numbers for the candidate against the
            // held-out numbers recorded when the current profile was promoted.
            val (keepNew, stopNew) = heldOut(pos, negAll)
            // The profile in use: the phone's own (with its numbers in the state file) or,
            // failing that, the one built into the APK, whose numbers count only if it
            // enforces here (another owner's numbers say nothing about this voice).
            val inUse = profileInUse(context)
            // Enforcing here means: owners allow it AND it was taught on this phone model
            // (2026-11-26); a profile from another phone neither enforces nor sets the bar.
            val inUseEnforces = WakeVerifier.load(context, quiet = true)?.enforcesOn(context) == true
            // The numbers of the profile in use: from this phone's training state if it
            // trained it, else from inside the file (one received from another device).
            val keepOld: Float; val stopOld: Float
            if (inUse != null && state.has("heldout_keep")) { keepOld = state.optDouble("heldout_keep", -1.0).toFloat(); stopOld = state.optDouble("heldout_stop", -1.0).toFloat() }
            else if (inUse != null && inUseEnforces) { keepOld = inUse.optDouble("heldout_keep", -1.0).toFloat(); stopOld = inUse.optDouble("heldout_stop", -1.0).toFloat() }
            else { keepOld = -1f; stopOld = -1f }
            val heldOutLine = "held out: keeps %.0f%% of own wakes, stops %.0f%% of negatives".format(Locale.US, keepNew * 100, stopNew * 100)
            if (keepOld >= 0f) {
                val worse = keepNew < keepOld - PROMOTE_TOLERANCE || stopNew < stopOld - PROMOTE_TOLERANCE ||
                    keepNew + stopNew < keepOld + stopOld
                if (worse) {
                    // Not promoted. Remember the clip count so the next attempt waits for
                    // RETRAIN_EVERY_NEW_REAL more real clips instead of retrying every call.
                    stateFile(context).writeText(state.put("real_clips", pos.size).put("false_clips", neg.size).put("aug", AUG_VERSION).put("bar", BAR_VERSION).put("last_rejected", stamp).toString())
                    WakeLog.i(TAG, "Candidate profile from ${pos.size} real clips not promoted ($heldOutLine; " +
                        "profile in use had %.0f%% and %.0f%%".format(Locale.US, keepOld * 100, stopOld * 100) + ") — keeping the profile in use")
                    return false
                }
            }
            val enforce = inUseEnforces || (keepNew >= AUTO_ENFORCE_KEEP && stopNew >= AUTO_ENFORCE_STOP)
            val owners = JSONArray().apply { if (enforce) put("*") }
            val json = JSONObject()
                .put("version", 3)
                .put("trained", "on ${Build.MODEL} $stamp from ${pos.size} real clips vs ${neg.size} own false + ${generic.size} generic negatives" +
                    (if (augRows > 0) " + $augRows noisy copies" else ""))
                .put("device", Build.MODEL)   // each phone keeps its own profile (2026-11-26)
                .put("threshold", threshold.toDouble())
                .put("mean", JSONArray(model.mean.map { it.toDouble() }))
                .put("scale", JSONArray(model.scale.map { it.toDouble() }))
                .put("coef", JSONArray(model.coef.map { it.toDouble() }))
                .put("intercept", model.intercept.toDouble())
                .put("owners", owners)   // "*": enforce wherever this file is; empty: log-only (see the class note)
                .put("heldout_keep", keepNew.toDouble()).put("heldout_stop", stopNew.toDouble())
                .put("note", "Trained on the phone from the owner's labelled wake clips (WakeVerifierTrainer). A noise/TV filter, not a voice lock.")
            profileFile(context).parentFile?.mkdirs()
            profileFile(context).writeText(json.toString())
            stateFile(context).writeText(JSONObject().put("real_clips", pos.size).put("false_clips", neg.size).put("aug", AUG_VERSION).put("bar", BAR_VERSION).put("trained", stamp)
                .put("heldout_keep", keepNew.toDouble()).put("heldout_stop", stopNew.toDouble()).toString())
            WakeLog.i(TAG, "Profile trained in ${System.currentTimeMillis() - t0} ms: ${pos.size} real vs ${negAll.size} negatives + $augRows noisy copies; " +
                "threshold %.3f keeps %d/%d own rows, stops %d/%d negative rows (training set); ".format(
                    Locale.US, threshold, ownScores.count { it >= threshold }, ownScores.size, stopped, negRows.size) + heldOutLine +
                (if (keepOld >= 0f) " — promoted over %.0f%% and %.0f%%".format(Locale.US, keepOld * 100, stopOld * 100) else " — first profile") +
                (if (enforce) "; enforcing" else "; log-only (below the ${(AUTO_ENFORCE_KEEP * 100).toInt()}%/${(AUTO_ENFORCE_STOP * 100).toInt()}% bar)"))
            return true
        } catch (e: Exception) {
            WakeLog.w(TAG, "Training failed: ${e.message}")
            return false
        } finally { busy = false }
    }

    /** The running score the teaching page shows (2026-12-05, Matt: "it needs to show the score
     *  rising for the good ones; I can't just do this over and over"). From PREVIEW_FROM clips
     *  on, the same five-fold held-out estimate the real training uses, on the clips so far
     *  against the generic negatives, recomputed once per new clip on a background thread;
     *  previewKeep/previewStop hold the last result and previewFor the clip count it was for. */
    @Volatile var previewKeep = -1f
    @Volatile var previewStop = -1f
    @Volatile var previewFor = -1
    fun resetPreview() { previewKeep = -1f; previewStop = -1f; previewFor = -1 }
    fun previewIfDue(context: Context, modelDir: String?) {
        if (busy) return
        busy = true
        try {
            val dir = clipDir(context)
            if (!dir.isDirectory) return
            if (modelDir != null) { backfillFeatures(dir, File(modelDir)); augmentFeatures(dir, File(modelDir)) }
            val pos = ArrayList<Clip>()
            for (f in dir.listFiles { x -> x.name.endsWith(".feat") && !x.name.endsWith(".aug.feat") } ?: emptyArray()) {
                val stem = f.name.removeSuffix(".feat")
                if (!File(dir, "$stem.real").exists() || File(dir, "$stem.false").exists()) continue
                val row = readFeat(f) ?: continue
                pos.add(Clip(row, readAug(File(dir, "$stem.aug.feat"))))
            }
            if (pos.size < PREVIEW_FROM || pos.size == previewFor) return
            val neg = loadGenericNegatives(context).map { Clip(it, emptyList()) }
            if (neg.isEmpty()) return
            val t0 = System.currentTimeMillis()
            val (keep, stop) = heldOut(pos, neg)
            previewKeep = keep; previewStop = stop; previewFor = pos.size
            WakeLog.i(TAG, "Teaching so far: ${pos.size} clips, held out keeps %.0f%% of own wakes, stops %.0f%% of negatives (%d ms)".format(Locale.US, keep * 100, stop * 100, System.currentTimeMillis() - t0))
        } catch (e: Exception) { WakeLog.w(TAG, "Preview failed: ${e.message}") } finally { busy = false }
    }

    /** The profile WakeVerifier.load would pick up right now: the phone's file (taught
     *  here or received). Null if there is none or it does not parse. */
    private fun profileInUse(context: Context): JSONObject? = try {
        val f = profileFile(context)
        if (f.isFile) JSONObject(f.readText()) else null
    } catch (_: Exception) { null }

    // The one-off reset of clips labelled before 2026-10-20 is gone (2026-11-03): every
    // phone it was for has been reinstalled since, and on a fresh install its first run
    // deleted a voice profile that had just arrived by sync (OnePlus, 04:56).

    // ── features ─────────────────────────────────────────────────────────────

    private fun readFeat(f: File): FloatArray? = try {
        val v = f.readText().trim().split(Regex("\\s+")).map { it.toFloat() }
        if (v.size == FEATS) v.toFloatArray() else null
    } catch (_: Exception) { null }

    /** Clips saved before features were recorded: run the saved WAV through the same
     *  mel → embedding models and pool the last 16 embeddings, exactly what the service
     *  had at the fire point (the clip ends with the chunk that fired). */
    private fun backfillFeatures(dir: File, modelDir: File) {
        val wavs = dir.listFiles { f -> f.name.endsWith(".wav") } ?: return
        val todo = wavs.filter { wav ->
            val stem = wav.name.removeSuffix(".wav")
            !File(dir, "$stem.feat").exists() && (File(dir, "$stem.real").exists() || File(dir, "$stem.false").exists())
        }
        if (todo.isEmpty()) return
        // Own sessions, not the service's: the audio loop is running inference on those at
        // the same time, and the service treats its sessions as single-threaded.
        val env = OrtEnvironment.getEnvironment()
        val mel = env.createSession(File(modelDir, "melspectrogram.onnx").absolutePath)
        val emb = env.createSession(File(modelDir, "embedding_model.onnx").absolutePath)
        var done = 0
        try {
            for (wav in todo) {
                val stem = wav.name.removeSuffix(".wav")
                try {
                    val pooled = featuresFromWav(wav, env, mel, emb) ?: continue
                    File(dir, "$stem.feat").writeText(pooled.joinToString(" ") { "%.5f".format(Locale.US, it) })
                    done++
                } catch (e: Exception) { WakeLog.w(TAG, "Features from ${wav.name} failed: ${e.message}") }
            }
        } finally { mel.close(); emb.close() }
        if (done > 0) WakeLog.i(TAG, "Computed features for $done older clips")
    }

    private fun featuresFromWav(wav: File, env: OrtEnvironment, mel: OrtSession, emb: OrtSession): FloatArray? =
        readWav(wav)?.let { featuresAtFirePoint(it, env, mel, emb, null) }

    /** 16 kHz mono 16-bit PCM as floats in [-1, 1), or null for an empty file. */
    private fun readWav(wav: File): FloatArray? {
        val bytes = wav.readBytes()
        if (bytes.size <= 44) return null
        val bb = java.nio.ByteBuffer.wrap(bytes, 44, bytes.size - 44).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        val n = (bytes.size - 44) / 2
        return FloatArray(n) { bb.getShort(44 + it * 2) / 32768f }
    }

    /** The 192 pooled features at the clip's fire point, streaming it in 80 ms chunks as
     *  the service does. Without a detector session the fire point is the clip's end (a
     *  saved clip ends with the chunk that fired); with one it is the window where the
     *  detector scores highest, which is what a noisy copy needs, since the noise can move
     *  the peak by a chunk or two. */
    private fun featuresAtFirePoint(pcm: FloatArray, env: OrtEnvironment, mel: OrtSession, emb: OrtSession, kws: OrtSession?): FloatArray? {
        val n = pcm.size
        val melBuf = ArrayDeque<FloatArray>(); val embBuf = ArrayDeque<FloatArray>()
        var best: FloatArray? = null; var bestScore = Float.NEGATIVE_INFINITY
        var i = 0
        while (i + CHUNK <= n) {
            val chunk = pcm.copyOfRange(i, i + CHUNK)
            val melOut = run(env, mel, chunk, longArrayOf(1, CHUNK.toLong()))
            for (f in 0 until MEL_FRAMES_PER_CHUNK) melBuf.addLast(FloatArray(MEL_BINS) { melOut[f * MEL_BINS + it] })
            while (melBuf.size > MEL_WINDOW) melBuf.removeFirst()
            if (melBuf.size == MEL_WINDOW) {
                val flatMel = FloatArray(MEL_WINDOW * MEL_BINS)
                melBuf.forEachIndexed { k, fr -> fr.copyInto(flatMel, k * MEL_BINS) }
                embBuf.addLast(run(env, emb, flatMel, longArrayOf(1, MEL_WINDOW.toLong(), MEL_BINS.toLong(), 1L)))
                while (embBuf.size > WINDOW) embBuf.removeFirst()
                if (kws != null && embBuf.size == WINDOW) {
                    val flatEmb = flatten(embBuf)
                    val score = run(env, kws, flatEmb, longArrayOf(1, WINDOW.toLong(), DIM.toLong()))[0]
                    if (score > bestScore) { bestScore = score; best = WakeVerifier.pooledFeatures(flatEmb, WINDOW, DIM) }
                }
            }
            i += CHUNK
        }
        if (kws != null) return best
        if (embBuf.size < WINDOW) return null
        return WakeVerifier.pooledFeatures(flatten(embBuf), WINDOW, DIM)
    }

    private fun flatten(embBuf: ArrayDeque<FloatArray>): FloatArray {
        val flatEmb = FloatArray(WINDOW * DIM)
        embBuf.forEachIndexed { k, e -> e.copyInto(flatEmb, k * DIM) }
        return flatEmb
    }

    private fun run(env: OrtEnvironment, session: OrtSession, data: FloatArray, shape: LongArray): FloatArray {
        val buf = FloatBuffer.allocate(data.size); buf.put(data); buf.rewind()
        val tensor = OnnxTensor.createTensor(env, buf, shape)
        val results = session.run(Collections.singletonMap(session.inputNames.iterator().next(), tensor))
        tensor.close()
        val out = (results[0] as OnnxTensor).floatBuffer.let { fb -> FloatArray(fb.remaining()).also { fb.get(it) } }
        results.close()
        return out
    }

    private fun loadGenericNegatives(context: Context): List<FloatArray> = try {
        val local = File(context.filesDir, "wake-word-models/generic_negatives.json")
        val text = if (local.isFile) local.readText() else context.assets.open("wake-word-models/generic_negatives.json").bufferedReader().readText()
        val rows = JSONObject(text).getJSONArray("rows")
        List(rows.length()) { r -> val a = rows.getJSONArray(r); FloatArray(a.length()) { a.getDouble(it).toFloat() } }
            .filter { it.size == FEATS }
    } catch (e: Exception) { WakeLog.w(TAG, "No generic negatives: ${e.message}"); emptyList() }

    // ── noisy copies ─────────────────────────────────────────────────────────

    /** Bumped when the noise recipe changes: every phone then recomputes its copies and
     *  teaches its profile again, once. */
    const val AUG_VERSION = 1
    /** Noise kind and level (speech over noise, dB). Moderate levels only: the desktop
     *  measurement taught at 10 and 5 dB and tested down to 0. */
    private val AUG_CONDS = listOf("fan" to 10, "fan" to 5, "road" to 10, "road" to 5)
    private const val BED_SECONDS = 12

    /** A labelled clip's training rows: its features at the fire point and, when its audio
     *  is still on the phone, the same features with each AUG_CONDS noise mixed in. A
     *  generic negative is a clip with no copies. */
    class Clip(val clean: FloatArray, val aug: List<FloatArray>) {
        val rows: List<FloatArray> get() = if (aug.isEmpty()) listOf(clean) else listOf(clean) + aug
    }

    /** Writes `<stem>.aug.feat` for every labelled clip whose WAV is here and has none
     *  yet: the recipe version on the first line, then one line per AUG_CONDS entry with
     *  the condition's name and the 192 features at the noisy clip's fire point. */
    private fun augmentFeatures(dir: File, modelDir: File) {
        val wavs = dir.listFiles { f -> f.name.endsWith(".wav") } ?: return
        val todo = wavs.filter { wav ->
            val stem = wav.name.removeSuffix(".wav")
            val labelled = File(dir, "$stem.real").exists() != File(dir, "$stem.false").exists()
            labelled && readAug(File(dir, "$stem.aug.feat")).isEmpty()
        }
        if (todo.isEmpty()) return
        val detFile = File(modelDir, "hey_zynk.onnx")
        if (!detFile.isFile) { WakeLog.w(TAG, "No detector model for noisy copies"); return }
        val env = OrtEnvironment.getEnvironment()
        val mel = env.createSession(File(modelDir, "melspectrogram.onnx").absolutePath)
        val emb = env.createSession(File(modelDir, "embedding_model.onnx").absolutePath)
        val kws = env.createSession(detFile.absolutePath)
        val beds = mapOf("fan" to fanBed(), "road" to roadBed())
        var done = 0; val t0 = System.currentTimeMillis()
        try {
            for (wav in todo) {
                val stem = wav.name.removeSuffix(".wav")
                try {
                    val pcm = readWav(wav) ?: continue
                    if (pcm.size < CHUNK * (MEL_WINDOW / MEL_FRAMES_PER_CHUNK + WINDOW)) continue   // too short for one full window
                    val rnd = java.util.Random(stem.hashCode().toLong())   // the same stretch of bed every time
                    val lines = ArrayList<String>()
                    for ((kind, db) in AUG_CONDS) {
                        val pooled = featuresAtFirePoint(mix(pcm, beds.getValue(kind), db, rnd), env, mel, emb, kws) ?: break
                        lines.add("$kind$db " + pooled.joinToString(" ") { "%.5f".format(Locale.US, it) })
                    }
                    if (lines.size != AUG_CONDS.size) continue
                    File(dir, "$stem.aug.feat").writeText("v$AUG_VERSION\n" + lines.joinToString("\n"))
                    done++
                } catch (e: Exception) { WakeLog.w(TAG, "Noisy copies of ${wav.name} failed: ${e.message}") }
            }
        } finally { mel.close(); emb.close(); kws.close() }
        if (done > 0) WakeLog.i(TAG, "Computed ${AUG_CONDS.size} noisy copies for each of $done clips in ${System.currentTimeMillis() - t0} ms")
    }

    /** The copies saved for a clip, or none when the file is missing, stale or damaged. */
    private fun readAug(f: File): List<FloatArray> = try {
        if (!f.isFile) emptyList() else {
            val lines = f.readLines()
            if (lines.firstOrNull() != "v$AUG_VERSION") emptyList()
            else lines.drop(1).mapNotNull { l ->
                val v = l.trim().split(Regex("\\s+")).drop(1).map { it.toFloat() }
                if (v.size == FEATS) v.toFloatArray() else null
            }.let { if (it.size == AUG_CONDS.size) it else emptyList() }
        }
    } catch (_: Exception) { emptyList() }

    /** Pink noise (Kellet's filter on white), unit RMS. */
    private fun pink(n: Int, rnd: java.util.Random): FloatArray {
        var b0 = 0.0; var b1 = 0.0; var b2 = 0.0; var b3 = 0.0; var b4 = 0.0; var b5 = 0.0; var b6 = 0.0
        val out = FloatArray(n)
        for (i in 0 until n) {
            val w = rnd.nextGaussian()
            b0 = 0.99886 * b0 + w * 0.0555179; b1 = 0.99332 * b1 + w * 0.0750759; b2 = 0.96900 * b2 + w * 0.1538520
            b3 = 0.86650 * b3 + w * 0.3104856; b4 = 0.55000 * b4 + w * 0.5329522; b5 = -0.7616 * b5 - w * 0.0168980
            out[i] = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362).toFloat(); b6 = w * 0.115926
        }
        return norm(out)
    }

    private fun rms(x: FloatArray): Float { var s = 0.0; for (v in x) s += v.toDouble() * v; return sqrt(s / x.size).toFloat() }
    private fun norm(x: FloatArray): FloatArray { val r = rms(x); return if (r == 0f) x else FloatArray(x.size) { x[it] / r } }

    /** Fourth-order Butterworth low-pass as two biquads (RBJ cookbook; Q 0.5412 and 1.3066). */
    private fun lowpass(x: FloatArray, fc: Double, fs: Double = 16000.0): FloatArray {
        var y = x
        for (q in doubleArrayOf(0.54119610, 1.30656296)) {
            val w0 = 2 * Math.PI * fc / fs; val cs = Math.cos(w0); val alpha = Math.sin(w0) / (2 * q)
            val a0 = 1 + alpha
            val b0 = (1 - cs) / 2 / a0; val b1 = (1 - cs) / a0; val b2 = b0; val a1 = -2 * cs / a0; val a2 = (1 - alpha) / a0
            val out = FloatArray(y.size); var x1 = 0.0; var x2 = 0.0; var y1 = 0.0; var y2 = 0.0
            for (i in y.indices) {
                val xi = y[i].toDouble(); val yi = b0 * xi + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2
                out[i] = yi.toFloat(); x2 = x1; x1 = xi; y2 = y1; y1 = yi
            }
            y = out
        }
        return y
    }

    /** A room fan: pink noise below 1.2 kHz with a 120 Hz motor hum. Unit RMS. */
    private fun fanBed(): FloatArray {
        val n = 16000 * BED_SECONDS
        val p = lowpass(pink(n, java.util.Random(20261203L)), 1200.0)
        return norm(FloatArray(n) { (p[it] + 0.3 * Math.sin(2 * Math.PI * 120 * it / 16000.0)).toFloat() })
    }

    /** A car at speed: broadband pink noise below 2.5 kHz with a slow swell. Unit RMS. */
    private fun roadBed(): FloatArray {
        val n = 16000 * BED_SECONDS
        val p = lowpass(pink(n, java.util.Random(20261204L)), 2500.0)
        return norm(FloatArray(n) { (p[it] * (1 + 0.3 * Math.sin(2 * Math.PI * 0.7 * it / 16000.0))).toFloat() })
    }

    /** The clip's speech level: the mean RMS of the loudest third of its 20 ms frames (the
     *  words, not the gaps). */
    private fun speechRms(x: FloatArray): Float {
        val frames = x.size / 320
        if (frames == 0) return rms(x)
        val r = FloatArray(frames) { f -> var s = 0.0; for (i in f * 320 until f * 320 + 320) s += x[i].toDouble() * x[i]; sqrt(s / 320).toFloat() }
        r.sort()
        val top = maxOf(1, frames / 3); var s = 0.0; for (i in frames - top until frames) s += r[i]
        return (s / top).toFloat()
    }

    /** The clip with a random stretch of the bed added, at `snrDb` of speech over noise. */
    private fun mix(x: FloatArray, bed: FloatArray, snrDb: Int, rnd: java.util.Random): FloatArray {
        val start = rnd.nextInt(maxOf(1, bed.size - x.size))
        val gain = speechRms(x) / Math.pow(10.0, snrDb / 20.0).toFloat()
        return FloatArray(x.size) { (x[it] + bed[(start + it) % bed.size] * gain).coerceIn(-1f, 1f) }
    }

    // ── held-out evaluation ──────────────────────────────────────────────────

    const val PROMOTE_TOLERANCE = 0.01f   // one point of sampling noise per rate
    private const val FOLDS = 5

    /** Five-fold estimate of (own-wake pass rate, negative stop rate) for a profile taught
     *  the way [trainIfDue] teaches it, each fold using its own 5th-percentile threshold
     *  exactly as the real profile does. Folds are by clip (deterministic), so a clip's
     *  noisy copies only ever train in the folds that train on the clip itself, and the
     *  test rows are the clips' own clean features: the numbers mean what they meant
     *  before the copies existed. */
    fun heldOut(pos: List<Clip>, neg: List<Clip>): Pair<Float, Float> {
        if (pos.size < FOLDS || neg.size < FOLDS) return 0f to 0f
        var kept = 0; var stopped = 0
        for (k in 0 until FOLDS) {
            val trainPos = pos.filterIndexed { i, _ -> i % FOLDS != k }.flatMap { it.rows }
            val trainNeg = neg.filterIndexed { i, _ -> i % FOLDS != k }.flatMap { it.rows }
            val testPos = pos.filterIndexed { i, _ -> i % FOLDS == k }
            val testNeg = neg.filterIndexed { i, _ -> i % FOLDS == k }
            val m = fit(trainPos, trainNeg)
            val own = trainPos.map { m.score(it) }.sorted()
            val thr = own[((own.size - 1) * 0.05).toInt()].coerceIn(0.05f, 0.5f)
            kept += testPos.count { m.score(it.clean) >= thr }
            stopped += testNeg.count { m.score(it.clean) < thr }
        }
        return kept.toFloat() / pos.size to stopped.toFloat() / neg.size
    }

    // ── logistic regression ──────────────────────────────────────────────────

    class Model(val mean: FloatArray, val scale: FloatArray, val coef: FloatArray, val intercept: Float) {
        fun score(x: FloatArray): Float {
            var z = intercept
            for (i in coef.indices) z += coef[i] * ((x[i] - mean[i]) / scale[i])
            return (1.0 / (1.0 + exp(-z.toDouble()))).toFloat()
        }
    }

    /** Same recipe as labs/wake_verifier/train.py (StandardScaler + balanced
     *  LogisticRegression, C = 0.05), solved by full-batch gradient descent. Checked
     *  against it on the desktop 2026-10-19 (labs/wake_verifier/verifier_sim.py). */
    fun fit(pos: List<FloatArray>, neg: List<FloatArray>, iters: Int = 1500, lr: Float = 0.05f, c: Float = 0.05f): Model {
        val n = pos.size + neg.size
        val x = ArrayList<FloatArray>(n).apply { addAll(pos); addAll(neg) }
        val y = FloatArray(n) { if (it < pos.size) 1f else 0f }
        val mean = FloatArray(FEATS); val scale = FloatArray(FEATS)
        for (d in 0 until FEATS) {
            var s = 0.0; for (r in x) s += r[d]; mean[d] = (s / n).toFloat()
            var v = 0.0; for (r in x) { val t = r[d] - mean[d]; v += t * t }
            scale[d] = sqrt(v / n).toFloat().let { if (it == 0f) 1f else it }
        }
        val z = Array(n) { r -> FloatArray(FEATS) { d -> (x[r][d] - mean[d]) / scale[d] } }
        val wPos = n / (2f * pos.size); val wNeg = n / (2f * neg.size)
        val lam = 1f / (c * n)
        val w = FloatArray(FEATS); var b = 0f
        val grad = FloatArray(FEATS)
        repeat(iters) {
            java.util.Arrays.fill(grad, 0f); var gb = 0f
            for (r in 0 until n) {
                var dot = b; val zr = z[r]
                for (d in 0 until FEATS) dot += w[d] * zr[d]
                val p = (1.0 / (1.0 + exp(-dot.toDouble()))).toFloat()
                val g = (p - y[r]) * (if (y[r] == 1f) wPos else wNeg)
                for (d in 0 until FEATS) grad[d] += g * zr[d]
                gb += g
            }
            for (d in 0 until FEATS) w[d] -= lr * (grad[d] / n + lam * w[d])
            b -= lr * (gb / n)
        }
        return Model(mean, scale, w, b)
    }
}
