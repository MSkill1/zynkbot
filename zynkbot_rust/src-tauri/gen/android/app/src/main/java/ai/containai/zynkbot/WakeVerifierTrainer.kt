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
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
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
 * Promotion (2026-12-09, KI-158): a newly taught profile takes the place of the one in
 * use when it is a working profile on clips it did not train on (five folds): it keeps
 * AUTO_ENFORCE_KEEP of the owner's wakes and stops AUTO_ENFORCE_STOP of the negatives.
 * From 2026-10-20 it had instead to match the numbers recorded on the day the profile in
 * use was promoted. Those came from an older, easier clip set and were never measured
 * again, so on the OnePlus 26 candidates in a row were turned down (97% and 97% against
 * a recorded 98% and 97%), and on the Pixel one that kept 90% of the owner's wakes lost
 * to a recorded 85% because it stopped 93% where 95% was on record. Every "Yes, that was
 * me" was kept and taught nothing. The profile those rules left in use is kept once as
 * hey_zynk_verifier.before.json, and the service logs its score beside the new one on
 * every detection, so the two can be compared on the same wakes.
 *
 * Second look (2026-12-09, KI-158): a clip the app itself filed "not the owner" (a sure
 * rejection, a turn that came to nothing, a card nobody answered) is the profile's own
 * word, and a profile taught from its own mistakes grows surer of them. So before every
 * training a second profile is fitted from the owner's clips against the built-in
 * negatives and the clips the owner said No to, never the automatic ones; an automatic
 * clip that one takes for the owner loses its label and is left out (secondLook). Measured
 * on the OnePlus's clips (labs/wake_verifier/replay.py): of ten of the owner's wakes
 * planted among the negatives it took nine back out, and the owner's held-out wakes kept
 * went from 92% to 95%. The price is the room's sounds most like the owner, which stay
 * unlearned: 3 or 4 in 100 of the room's clips, and about one more false trigger in 100
 * gets through.
 *
 * The negatives are capped at MAX_FALSE_CLIPS, as the owner's clips are, and only the
 * newest FALSE_CLIPS_WITH_COPIES keep their noisy copies: the OnePlus held 3,648 against
 * 62 of its owner's and fitted some 18,000 rows six times at every training.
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
    const val RETRAIN_EVERY_NEW_FALSE = 25  // ... or this many new false ones (the room's TV, 2026-11-27; ten until 2026-12-09: replayed on the OnePlus's clips it stopped no more and trained twice as often)
    /** The most "not the owner" clips kept, and how many of the newest keep their four noisy
     *  copies (2026-12-09, KI-158). There was no limit on either: the OnePlus held 3,648 and
     *  fitted some 18,000 rows six times at every training. Replayed on its clips, 2,000 with
     *  copies for the newest 300 let through no more false triggers than keeping everything
     *  (49 and 45 of 1,345) at a fifth of the rows; the newest 600 alone let 59 through: what
     *  the television said last week still teaches, its noisy copies do not. */
    const val MAX_FALSE_CLIPS = 2000
    const val FALSE_CLIPS_WITH_COPIES = 300
    /** The first words of the label of a clip the owner answered No to on "Was that you?", or
     *  tapped away while its turn was still listening ([FALSE_TAPPED], 2026-12-17). Every
     *  other "not the owner" label is the app's own guess and goes through [secondLook]:
     *  "false auto" (a sure rejection, a card nobody answered), "false empty" (a turn that came
     *  to nothing), "false silence" (no voice in the audio), and the bare "false" of clips
     *  filed before 2026-12-09, whose reason is not on record. */
    const val FALSE_SAID = "false said"
    /** The label of a wake the owner tapped away. It begins with [FALSE_SAID], so the trainer
     *  takes it at its word and keeps it longest. */
    const val FALSE_TAPPED = "$FALSE_SAID by a tap on the Z"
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

    /** Whether a newly taught profile takes the place of the one in use: when it is a working
     *  profile by its own held-out test. It is not measured against what the profile in use
     *  scored on the day it was promoted, which was another and easier clip set (KI-158; the
     *  Pixel's 90% and 93% was turned down against a recorded 85% and 95%). */
    fun replacesProfileInUse(keep: Float, stop: Float): Boolean = keep >= AUTO_ENFORCE_KEEP && stop >= AUTO_ENFORCE_STOP

    /** What a turn that came to nothing says about the wake that started it. Nothing, when the
     *  profile was as sure of the owner as it must be to file a clip as the owner's: in a loud
     *  car the question is not understood, and the wake was real all the same (a tester on
     *  beta 2, KI-158). Below that the clip is filed "not the owner", as the television's
     *  are (KI-112), and the second look decides whether it stays. */
    fun emptyTurnFilesFalse(ownerScore: Float): Boolean = ownerScore < WakeWordService.TRAIN_REAL_MIN_SCORE

    /** What the end of a turn writes beside the clip of the wake that started it. */
    enum class ClipVerdict { OWNER, NOT_OWNER_SAID, NOT_OWNER_GUESS, NOTHING_LOW_SCORE, NOTHING_SURE_OWNER }

    /** How a turn's end labels the wake's clip. `ownerScore` is what the voice profile gave
     *  the wake, under zero when there was none.
     *  - `tappedAway`: the owner tapped the Z while the turn was still listening. That is the
     *    owner's own word that the wake was not meant, whatever the profile scored: the clip
     *    is "not the owner" and taken at its word, like a No on "Was that you?" (Matt,
     *    2026-12-17: "I thought that had been happening." Of the seven wakes he tapped away
     *    in a day on the OnePlus, four had scored 0.80 or more and taught nothing, and three
     *    were filed as a guess, which the second look lets go when the clip sounds like the
     *    owner. It does: it is the owner talking, KI-190). A tap later than that, on an
     *    answer being spoken, only stops the answer and is not reported as this.
     *  - an answer spoken (`real`): the owner's from TRAIN_REAL_MIN_SCORE up, else nothing.
     *  - a clock command done (`real` and `proof`): the owner's at any score.
     *  - a turn that came to nothing: a guess of "not the owner", and nothing at all when the
     *    profile was sure of the owner ([emptyTurnFilesFalse]). */
    fun clipVerdict(real: Boolean, proof: Boolean, tappedAway: Boolean, ownerScore: Float): ClipVerdict = when {
        tappedAway -> ClipVerdict.NOT_OWNER_SAID
        real && !proof && ownerScore >= 0f && ownerScore < WakeWordService.TRAIN_REAL_MIN_SCORE -> ClipVerdict.NOTHING_LOW_SCORE
        real -> ClipVerdict.OWNER
        ownerScore >= 0f && !emptyTurnFilesFalse(ownerScore) -> ClipVerdict.NOTHING_SURE_OWNER
        else -> ClipVerdict.NOT_OWNER_GUESS
    }

    /** The second look (see the class note): which of the `auto` clips, the ones the app filed
     *  "not the owner" on its own, a profile taught without them takes for the owner. `trusted`
     *  is what that profile is taught against: the built-in negatives and the clips the owner
     *  said No to. True means "sounds like the owner: leave it out". */
    fun secondLook(pos: List<Clip>, trusted: List<Clip>, auto: List<Clip>): BooleanArray {
        if (pos.isEmpty() || trusted.isEmpty() || auto.isEmpty()) return BooleanArray(auto.size)
        val posRows = pos.flatMap { it.rows }
        val model = fit(posRows, trusted.flatMap { it.rows })
        val own = posRows.map { model.score(it) }.sorted()
        val threshold = own[((own.size - 1) * 0.05).toInt()].coerceIn(0.05f, 0.5f)
        return BooleanArray(auto.size) { model.score(auto[it].clean) >= threshold }
    }

    /** Which "not the owner" clips go past the cap: the oldest of the app's own guesses, and
     *  a clip the owner said No to only once the guesses are gone. `clips`: stem (a timestamp,
     *  so it sorts by age) and whether the owner said No. */
    fun falseClipsToDrop(clips: List<Pair<String, Boolean>>, cap: Int): List<String> {
        val extra = clips.size - cap
        if (extra <= 0) return emptyList()
        return (clips.filter { !it.second }.map { it.first }.sorted() + clips.filter { it.second }.map { it.first }.sorted()).take(extra)
    }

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
    // BAR_VERSION 2 (2026-12-09, KI-158): the rules for which profile is in use and which clips
    // teach it changed, so every phone teaches itself again once from the clips it holds.
    const val AUTO_ENFORCE_KEEP = 0.845f
    const val AUTO_ENFORCE_STOP = 0.9f
    const val BAR_VERSION = 2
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
    /** One of the phone's "not the owner" clips: its stem, its rows, and whether the owner said so. */
    private class NegClip(val stem: String, val clip: Clip, val said: Boolean)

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
            val posStems = ArrayList<String>(); val negStems = ArrayList<String>()
            for (f in dir.listFiles { x -> x.name.endsWith(".feat") && !x.name.endsWith(".aug.feat") } ?: emptyArray()) {
                val stem = f.name.removeSuffix(".feat")
                val real = File(dir, "$stem.real").exists(); val falseL = File(dir, "$stem.false").exists()
                if (real == falseL) continue    // unlabelled, or both (KI-076): not training material
                val row = readFeat(f) ?: continue
                val clip = Clip(row, readAug(File(dir, "$stem.aug.feat")))
                if (real) { pos.add(clip); posStems.add(stem) } else { neg.add(clip); negStems.add(stem) }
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
            val t0 = System.currentTimeMillis()
            // The second look (see the class note): the app's own "not the owner" guesses that
            // a profile taught without them takes for the owner lose their label. With its
            // audio still here such a clip leaves by age like any unlabelled one; without,
            // its features go now, since nothing else would ever remove them.
            val negs = neg.indices.map { i -> NegClip(negStems[i], neg[i], try { File(dir, "${negStems[i]}.false").readText().startsWith(FALSE_SAID) } catch (_: Exception) { false }) }
            val guesses = negs.filter { !it.said }
            val likeOwner = secondLook(pos, generic + negs.filter { it.said }.map { it.clip }, guesses.map { it.clip })
            val gone = HashSet<String>()
            for ((j, g) in guesses.withIndex()) if (likeOwner[j]) {
                gone.add(g.stem)
                File(dir, "${g.stem}.false").delete(); File(dir, "${g.stem}.aug.feat").delete()
                if (!File(dir, "${g.stem}.wav").exists()) File(dir, "${g.stem}.feat").delete()
            }
            val leftOut = gone.size
            if (leftOut > 0) WakeLog.i(TAG, "Second look: $leftOut of ${guesses.size} clips the app had filed as not the owner sound like the owner to a profile taught without them; their label is removed and they teach nothing")
            // Past the cap the oldest go, all of each, as with the owner's clips above.
            val capped = falseClipsToDrop(negs.filter { it.stem !in gone }.map { it.stem to it.said }, MAX_FALSE_CLIPS)
            for (stem in capped) { gone.add(stem); for (ext in listOf("wav", "scores.txt", "feat", "aug.feat", "false")) File(dir, "$stem.$ext").delete() }
            if (capped.isNotEmpty()) WakeLog.i(TAG, "Dropped the ${capped.size} oldest not-the-owner clips; ${negs.size - gone.size} kept (the cap is $MAX_FALSE_CLIPS)")
            // Oldest first from here on. Only the newest FALSE_CLIPS_WITH_COPIES keep their
            // noisy copies; an older clip teaches by its own row alone and its copies go.
            val keptNeg = negs.filter { it.stem !in gone }.sortedBy { it.stem }
            neg.clear()
            for ((i, n) in keptNeg.withIndex()) {
                if (i < keptNeg.size - FALSE_CLIPS_WITH_COPIES && n.clip.aug.isNotEmpty()) { File(dir, "${n.stem}.aug.feat").delete(); neg.add(Clip(n.clip.clean, emptyList())) }
                else neg.add(n.clip)
            }
            val saidNo = negs.count { it.said && it.stem !in gone }
            val negAll = ArrayList<Clip>(neg.size + generic.size).apply { addAll(neg); addAll(generic) }
            if (negAll.isEmpty()) { WakeLog.w(TAG, "Not training: no negatives"); return false }
            val posRows = pos.flatMap { it.rows }; val negRows = negAll.flatMap { it.rows }
            val augRows = (posRows.size - pos.size) + (negRows.size - negAll.size)
            val model = fit(posRows, negRows)
            val ownScores = posRows.map { model.score(it) }.sorted()
            val p5 = ownScores[((ownScores.size - 1) * 0.05).toInt()]
            val threshold = p5.coerceIn(0.05f, 0.5f)
            val stopped = negRows.count { model.score(it) < threshold }
            val stamp = SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.US).format(Date())

            // Promotion (KI-158, see the class note): a working profile by its own held-out
            // test takes the place of the one in use.
            val (keepNew, stopNew) = heldOut(pos, negAll)
            // The profile in use: the phone's own (with its numbers in the state file) or,
            // failing that, the one built into the APK, whose numbers count only if it
            // enforces here (another owner's numbers say nothing about this voice).
            val inUse = profileInUse(context)
            // Enforcing here means: owners allow it AND it was taught on this phone model
            // (2026-11-26); a profile from another phone neither enforces nor sets the bar.
            val inUseEnforces = WakeVerifier.load(context, quiet = true)?.enforcesOn(context) == true
            // What the profile in use had on record, for the log line only.
            val keepOld = inUse?.optDouble("heldout_keep", -1.0)?.toFloat() ?: -1f
            val stopOld = inUse?.optDouble("heldout_stop", -1.0)?.toFloat() ?: -1f
            val heldOutLine = "held out: keeps %.0f%% of own wakes, stops %.0f%% of negatives".format(Locale.US, keepNew * 100, stopNew * 100)
            val works = replacesProfileInUse(keepNew, stopNew)
            if (inUse != null && inUseEnforces && !works) {
                // Below the bar: the profile in use stays (enforcement is never switched off
                // by a retrain). Remember the clip counts so the next attempt waits for new
                // clips instead of retrying every call.
                stateFile(context).writeText(state.put("real_clips", pos.size).put("false_clips", neg.size).put("aug", AUG_VERSION).put("bar", BAR_VERSION).put("last_rejected", stamp).toString())
                WakeLog.i(TAG, "Candidate profile from ${pos.size} real clips not promoted ($heldOutLine; below the ${(AUTO_ENFORCE_KEEP * 100).toInt()}%/${(AUTO_ENFORCE_STOP * 100).toInt()}% bar) — keeping the profile in use")
                return false
            }
            val enforce = works
            // The profile the older rules left in use is kept once, so the log can show its
            // score beside the new one on the same wakes (WakeWordService, "old=").
            if (inUse != null && inUse.optInt("rules", 1) < BAR_VERSION) {
                try { WakeVerifier.beforeFile(context).writeText(inUse.toString()); WakeLog.i(TAG, "The profile in use until now (${inUse.optString("trained", "?")}) is kept as the old profile, for comparison in this log") } catch (_: Exception) {}
            }
            val owners = JSONArray().apply { if (enforce) put("*") }
            val json = JSONObject()
                .put("version", 3)
                .put("trained", "on ${Build.MODEL} $stamp from ${pos.size} real clips vs ${neg.size} own false + ${generic.size} generic negatives" +
                    (if (augRows > 0) " + $augRows noisy copies" else ""))
                .put("rules", BAR_VERSION)    // which set of rules taught it (2: KI-158)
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
            WakeLog.i(TAG, "Profile trained in ${System.currentTimeMillis() - t0} ms: ${pos.size} real vs ${negAll.size} negatives (${neg.size} of this phone's, $saidNo of them by the owner's No, $leftOut left out by the second look, ${capped.size} dropped past the cap) + $augRows noisy copies; " +
                "threshold %.3f keeps %d/%d own rows, stops %d/%d negative rows (training set); ".format(
                    Locale.US, threshold, ownScores.count { it >= threshold }, ownScores.size, stopped, negRows.size) + heldOutLine +
                (if (inUse == null) " — first profile" else if (keepOld >= 0f) " — in place of the profile that had %.0f%% and %.0f%% on record".format(Locale.US, keepOld * 100, stopOld * 100) else " — in place of the profile in use") +
                (if (enforce) "; enforcing" else "; log-only (below the ${(AUTO_ENFORCE_KEEP * 100).toInt()}%/${(AUTO_ENFORCE_STOP * 100).toInt()}% bar)"))
            refitMidSpeechLine(context)   // the real clips changed: the pause rule's line follows them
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

    /** The words of the listening notification while a teaching is unfinished (2027-01-02).
     *  Until the teaching is done "Hey Zynk" counts only with the Voice page open and is
     *  otherwise ignored without a sign, so the one standing notification says so. */
    fun teachingNotice(count: Int, target: Int): String =
        "Teaching \"Hey Zynk\" is not finished: $count of $target. Tap to go on."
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
    // ── how the sound ran up to a detection (KI-190) ─────────────────────────────

    /** In a clip that ends at a detection: `run` is the length in seconds of the last
     *  unbroken stretch of sound (a break under 0.2 s does not end it), `pause` the quiet
     *  just before that stretch, and `lead` the share of the clip's first 1.6 s that had
     *  sound. "Hey Zynk" said after a pause gives a short run and a long pause; the same
     *  sounds met in the middle of a sentence give a long run and a full lead. */
    data class LeadIn(val run: Float, val pause: Float, val lead: Float)

    /** "In the middle of talking" (KI-190): the phrase ended an unbroken stretch of sound
     *  longer than this phone's line. A real "Hey Zynk" takes about 0.4 s and follows a
     *  pause; the same sounds inside a sentence, or a longer phrase that sounds like it,
     *  run on. The first line, of 2026-12-16, was 1.6 s and also asked for sound in more
     *  than half of the lead-in. In a day on the OnePlus it cost no real wake and stopped
     *  8 wakes nobody meant; of the 26 that still started a turn, 12 read as more than
     *  0.6 s of sound, where the 11 meant ones read as 0.38 to 0.50 s. Most of those 12
     *  followed a pause, so the lead-in is no longer asked about (Matt, 2026-12-17: "go
     *  ahead"). The numbers of every detection are logged, so the line can be moved from
     *  the owner's own use. */
    const val MID_SPEECH_RUN = 0.6f

    /** The line as one phone uses it. Microphones differ (Matt, 2026-12-16: "code this in a
     *  way that adapts to different devices"): some press quiet up, some cut it to nothing,
     *  and a phrase that reads as 0.4 s of sound on one reads longer on another. So each
     *  phone fits the line to its own real wakes, the same clips its voice profile is
     *  taught on, and does not use the rule where they do not fit it. */
    data class MidSpeechLine(val run: Float, val inUse: Boolean, val why: String)

    /** Fewer real clips held as sound than this: nothing to fit the line to, so the rule is
     *  not used. A phone that was just taught has twenty. */
    const val MID_SPEECH_MIN_CLIPS = 10
    /** A real wake's own run on this microphone, plus this, is the least the line can be. */
    const val MID_SPEECH_MARGIN = 0.15f
    /** Real wakes that mostly read longer than this, or with this much sound before them,
     *  say the measure does not read this microphone: the rule is not used here. */
    const val MID_SPEECH_MAX_REAL_RUN = 1.2f
    const val MID_SPEECH_MAX_REAL_LEAD = 0.3f
    /** The line may refuse no more than this share of the phone's own real wakes. Where
     *  more of them run long it moves out, 0.2 s at a time. */
    const val MID_SPEECH_MAX_REFUSED = 0.10f
    /** A clip is 3.2 s: past this a line catches nothing and the rule is not used. */
    const val MID_SPEECH_RUN_CEILING = 2.8f
    /** A run is counted in steps of 0.02 s. "Longer than the line" means by a whole step,
     *  so that 0.60 s is not over a line of 0.6 s by the grace of rounding. */
    private const val RUN_STEP_HALF = 0.01f
    private fun runsPast(run: Float, line: Float) = run > line + RUN_STEP_HALF

    fun midSpeechLineFor(real: List<LeadIn>): MidSpeechLine {
        if (real.size < MID_SPEECH_MIN_CLIPS)
            return MidSpeechLine(MID_SPEECH_RUN, false, "not used: ${real.size} real clips are too few to fit it to this phone")
        val runs = real.map { it.run }.sorted()
        val leads = real.map { it.lead }.sorted()
        val midRun = runs[runs.size / 2]
        val midLead = leads[leads.size / 2]
        if (midRun > MID_SPEECH_MAX_REAL_RUN || midLead > MID_SPEECH_MAX_REAL_LEAD)
            return MidSpeechLine(MID_SPEECH_RUN, false,
                "not used: on this microphone a real wake reads as %.2f s of sound with %.2f of the lead-in sounding".format(Locale.US, midRun, midLead))
        var run = max(MID_SPEECH_RUN, midRun + MID_SPEECH_MARGIN)
        fun refused(line: Float) = real.count { runsPast(it.run, line) }
        while (run <= MID_SPEECH_RUN_CEILING && refused(run) > real.size * MID_SPEECH_MAX_REFUSED) run += 0.2f
        if (run > MID_SPEECH_RUN_CEILING)
            return MidSpeechLine(MID_SPEECH_RUN, false, "not used: no line refuses fewer than one in ten of this phone's ${real.size} real wakes")
        return MidSpeechLine(run, true,
            "fitted to ${real.size} real clips (a real wake reads as %.2f s here; the line would have refused ${refused(run)} of them)".format(Locale.US, midRun))
    }

    /** The line in use on this phone. None until its stored clips have been read, a few
     *  seconds after the listener starts. */
    @Volatile var midSpeechLine = MidSpeechLine(MID_SPEECH_RUN, false, "not used: this phone's clips have not been read yet")
        private set

    fun midSpeech(li: LeadIn, line: MidSpeechLine = midSpeechLine): Boolean = line.inUse && runsPast(li.run, line.run)

    /** Logged with every detection and, once per start, over the stored clips. Sound is
     *  judged against the clip's own quietest tenth, so a far voice and a near one read
     *  alike. Null for a clip under a second or one with no sound in it. */
    fun leadIn(pcm: FloatArray, rate: Int = 16000): LeadIn? {
        val fl = rate / 50                                  // 20 ms
        val n = pcm.size / fl
        if (n < 50) return null
        val db = FloatArray(n) { i ->
            var sum = 0.0; val o = i * fl
            for (k in 0 until fl) { val v = pcm[o + k].toDouble(); sum += v * v }
            (20.0 * log10(sqrt(sum / fl + 1e-12) + 1e-9)).toFloat()
        }
        val sorted = db.sortedArray()
        val floor = sorted[((n - 1) * 0.10f).toInt()]
        val line = max(floor + 12f, sorted[n - 1] - 28f)
        val on = BooleanArray(n) { db[it] > line }
        var end = n - 1
        while (end >= 0 && !on[end]) end--
        if (end < 0) return null
        val gap = 10                                        // 0.2 s
        var start = end; var quiet = 0; var i = end
        while (i >= 0) {
            if (on[i]) { start = i; quiet = 0 } else { quiet++; if (quiet > gap) break }
            i--
        }
        var j = start - 1; var before = 0
        while (j >= 0 && !on[j]) { before++; j-- }
        val first = min(n, 80)                              // 1.6 s
        var sounded = 0
        for (k in 0 until first) if (on[k]) sounded++
        return LeadIn((end - start + 1) * 0.02f, before * 0.02f, sounded.toFloat() / first)
    }

    /** The same over the microphone chunks the service holds at a detection. */
    fun leadIn(chunks: List<ShortArray>): LeadIn? {
        val total = chunks.sumOf { it.size }
        val pcm = FloatArray(total)
        var o = 0
        for (c in chunks) for (v in c) pcm[o++] = v / 32768f
        return leadIn(pcm)
    }

    /** The measure of every clip still held as sound: the owner's real ones, then the rest. */
    private fun storedLeadIns(context: Context): Pair<List<LeadIn>, List<LeadIn>> {
        val dir = clipDir(context)
        val real = ArrayList<LeadIn>(); val other = ArrayList<LeadIn>()
        for (w in (dir.listFiles { f -> f.name.endsWith(".wav") } ?: emptyArray()).sortedBy { it.name }) {
            // A clip can be pruned while this reads: that one is skipped, not the whole count.
            val pcm = try { readWav(w) } catch (_: Exception) { null } ?: continue
            val li = leadIn(pcm) ?: continue
            if (File(dir, w.name.removeSuffix(".wav") + ".real").exists()) real.add(li) else other.add(li)
        }
        return real to other
    }

    /** Fits the line to the real clips this phone holds now: at each start of the listener
     *  and after each training of the voice profile, so a phone taught today has its line
     *  today. Says so in the wake log when the line is new. */
    fun refitMidSpeechLine(context: Context, real: List<LeadIn>? = null) {
        try {
            val line = midSpeechLineFor(real ?: storedLeadIns(context).first)
            val was = midSpeechLine
            midSpeechLine = line
            if (line != was) WakeLog.i(TAG, "Mid-speech line on this phone (${Build.MODEL}): " +
                (if (line.inUse) "run > %.2f s; ".format(Locale.US, line.run) else "") + line.why)
        } catch (e: Exception) {
            WakeLog.w(TAG, "Mid-speech line not fitted: ${e.message}")
        }
    }

    @Volatile private var leadInLogged = false

    /** Once per start of the app: the measure over every clip still held as sound, the
     *  owner's real ones and the newest others. The real ones fit the line to this phone
     *  (`midSpeechLineFor`), and all of them go into the wake log as numbers (run/pause/lead
     *  per clip, sixteen to a line). Nothing of the sound itself is written. */
    fun logLeadInOfStoredClips(context: Context) {
        if (leadInLogged) return
        leadInLogged = true
        try {
            val (real, other) = storedLeadIns(context)
            refitMidSpeechLine(context, real)
            fun cell(li: LeadIn) = "%.2f/%.2f/%.2f".format(Locale.US, li.run, li.pause, li.lead)
            WakeLog.i(TAG, "Lead-in of stored clips: ${real.size} real, ${other.size} other (run/pause/lead in seconds and share)")
            real.chunked(16).forEachIndexed { k, part -> WakeLog.i(TAG, "Lead-in real ${k + 1}: ${part.joinToString(" ") { cell(it) }}") }
            other.chunked(16).forEachIndexed { k, part -> WakeLog.i(TAG, "Lead-in other ${k + 1}: ${part.joinToString(" ") { cell(it) }}") }
        } catch (e: Exception) {
            WakeLog.w(TAG, "Lead-in of stored clips not measured: ${e.message}")
        }
    }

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
