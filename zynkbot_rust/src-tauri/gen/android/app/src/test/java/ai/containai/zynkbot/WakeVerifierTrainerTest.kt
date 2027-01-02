package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

/** The pure parts of the on-phone trainer: the fit and the held-out estimate that
 *  decides whether a retrained profile is promoted. Synthetic 192-number rows. */
class WakeVerifierTrainerTest {
    private val dim = 192

    /** Rows around a centre with Gaussian spread `sd`. */
    private fun cloud(n: Int, centre: Float, sd: Float, seed: Int): List<WakeVerifierTrainer.Clip> {
        val r = Random(seed)
        // Clips with no noisy copies (the trainer's unit since 2026-12-03).
        return List(n) { WakeVerifierTrainer.Clip(FloatArray(dim) { centre + (r.nextFloat() + r.nextFloat() + r.nextFloat() - 1.5f) * sd }, emptyList()) }
    }

    @Test fun `separable owner and noise clips score well held out`() {
        val pos = cloud(40, 1f, 0.3f, 1)
        val neg = cloud(120, -1f, 0.3f, 2)
        val (keep, stop) = WakeVerifierTrainer.heldOut(pos, neg)
        assertTrue("keep $keep", keep >= 0.9f)
        assertTrue("stop $stop", stop >= 0.9f)
    }

    @Test fun `indistinguishable clips do not score well held out`() {
        val pos = cloud(40, 0f, 1f, 3)
        val neg = cloud(120, 0f, 1f, 4)
        val (keep, stop) = WakeVerifierTrainer.heldOut(pos, neg)
        // With no signal the model only fits noise: whatever it stops, it loses the
        // owner's own held-out clips in return. The pair is clearly worse than the
        // separable case, which is what the promotion rule compares.
        assertTrue("keep $keep stop $stop", keep + stop < 1.5f)
    }

    @Test fun `too few clips for folds gives zero rather than a crash`() {
        val (keep, stop) = WakeVerifierTrainer.heldOut(cloud(3, 1f, 0.1f, 5), cloud(3, -1f, 0.1f, 6))
        assertTrue(keep == 0f && stop == 0f)
    }

    @Test
    fun theCardAsksOnlyWhenTheProfileIsInDoubt() {
        val ask = WakeVerifierTrainer::askAboutRejection
        // A profile that knows its owner: the doubt band asks, room sound at 0.03 does not.
        assertEquals(true, ask(0.24f, false, 1_000L, 0L))
        assertEquals(true, ask(0.20f, false, 1_000L, 0L))
        assertEquals(false, ask(0.03f, false, 1_000L, 0L))
        // A young profile gave its owner 0.06, so it asks; not within ten minutes of a No.
        assertEquals(true, ask(0.06f, true, 1_000L, 0L))
        val quietUntil = 1_000L + WakeVerifierTrainer.CONFIRM_QUIET_MS
        assertEquals(false, ask(0.03f, true, 2_000L, quietUntil))
        assertEquals(true, ask(0.30f, true, 2_000L, quietUntil))
        assertEquals(true, ask(0.03f, true, quietUntil, quietUntil))
    }

    @Test
    fun pastTheCapTheOldestClipsGoAndTheNewestVouchedForStay() {
        // Under the cap: nothing goes.
        assertEquals(emptyList<String>(), WakeVerifierTrainer.clipsToDrop(listOf("a" to false, "b" to true), 2))
        // Six clips, room for four: the two oldest go, except that the newest two vouched-for
        // clips (cap / 2) are passed over, so "1" stays and "2" and "3" go.
        val clips = listOf("1" to true, "2" to false, "3" to false, "4" to true, "5" to false, "6" to false)
        assertEquals(listOf("2", "3"), WakeVerifierTrainer.clipsToDrop(clips, 4))
        // More vouched-for clips than half the cap: the older of them are ordinary clips again,
        // so a phone full of them still makes room for new ones.
        val allVouched = (1..6).map { it.toString() to true }
        assertEquals(listOf("1", "2"), WakeVerifierTrainer.clipsToDrop(allVouched, 4))
    }

    @Test
    fun pastTheCapTheClipMostLikeAnotherGoesFirstAndTheOddOnesOutStay() {
        // Six clips, room for four. "1", "2" and "5" are near-copies of each other; "3", "4"
        // and "6" are each unlike the rest. Two near-copies go, the older first, and the
        // oldest odd one out, "3", stays. With a cap of 40 the newest four would be kept
        // regardless; at 4 the newest tenth is nobody.
        val a = floatArrayOf(1f, 0f, 0f); val b = floatArrayOf(0f, 1f, 0f); val c = floatArrayOf(0f, 0f, 1f); val d = floatArrayOf(0.7f, 0.7f, 0f)
        val clips = listOf(
            WakeVerifierTrainer.DropCandidate("1", false, a), WakeVerifierTrainer.DropCandidate("2", false, floatArrayOf(0.99f, 0.1f, 0f)),
            WakeVerifierTrainer.DropCandidate("3", false, b), WakeVerifierTrainer.DropCandidate("4", false, c),
            WakeVerifierTrainer.DropCandidate("5", false, floatArrayOf(0.98f, 0.12f, 0f)), WakeVerifierTrainer.DropCandidate("6", false, d))
        assertEquals(listOf("2", "1"), WakeVerifierTrainer.clipsToDrop(clips, 4))
        // A clip with no features is as redundant as can be: it goes before any other.
        val noFeat = clips + WakeVerifierTrainer.DropCandidate("0", false, null)
        assertEquals("0", WakeVerifierTrainer.clipsToDrop(noFeat, 6).first())
        // The newest tenth of the cap stays whatever it is like: cap 20, 22 clips, "22" and
        // "21" are copies of "1" but the newest two, so the copies that go are older ones.
        val many = (1..22).map { i -> WakeVerifierTrainer.DropCandidate(i.toString().padStart(2, '0'), false, if (i == 1 || i >= 21) a else floatArrayOf(i.toFloat(), 1f, i * 0.5f)) }
        val gone = WakeVerifierTrainer.clipsToDrop(many, 20)
        assertEquals(2, gone.size)
        assertEquals(false, "21" in gone || "22" in gone)
        assertEquals(true, "01" in gone)
    }

    // ── KI-158 (2026-12-09): which profile is in use, and which clips teach it ──

    @Test
    fun aWorkingProfileTakesThePlaceOfTheOneInUseWhateverWasOnRecord() {
        val replaces = WakeVerifierTrainer::replacesProfileInUse
        // The Pixel, 2026-12-09: keeps 90%, stops 93%. Turned down under the old rule
        // because the profile in use had 85% and 95% on record from an easier day.
        assertEquals(true, replaces(0.90f, 0.93f))
        // The OnePlus: 97% and 97%, turned down 26 times against a recorded 98% and 97%.
        assertEquals(true, replaces(0.97f, 0.97f))
        // 17 of 20 kept is the bar itself.
        assertEquals(true, replaces(17f / 20f, 0.90f))
        // Below the bar on either side the profile in use stays.
        assertEquals(false, replaces(0.80f, 0.99f))
        assertEquals(false, replaces(0.99f, 0.85f))
    }

    @Test
    fun anEmptyTurnDoesNotFileASureWakeAsNotTheOwner() {
        // As sure as a clip must be to be filed as the owner's: the empty turn says nothing.
        assertEquals(false, WakeVerifierTrainer.emptyTurnFilesFalse(0.80f))
        assertEquals(false, WakeVerifierTrainer.emptyTurnFilesFalse(0.97f))
        // The television got through at 0.56 to 0.79 and was answered by nothing: filed.
        assertEquals(true, WakeVerifierTrainer.emptyTurnFilesFalse(0.56f))
        assertEquals(true, WakeVerifierTrainer.emptyTurnFilesFalse(0.79f))
    }

    @Test fun `a wake tapped away while listening is filed at the owner's word, whatever it scored`() {
        val v = WakeVerifierTrainer.ClipVerdict.NOT_OWNER_SAID
        // KI-190: four of the seven wakes tapped away in a day had scored 0.80 or more.
        for (score in listOf(-1f, 0.2f, 0.56f, 0.80f, 0.93f, 0.99f))
            assertEquals(v, WakeVerifierTrainer.clipVerdict(real = false, proof = false, tappedAway = true, ownerScore = score))
        // Its label is one the trainer takes at its word: no second look, kept longest.
        assertTrue(WakeVerifierTrainer.FALSE_TAPPED.startsWith(WakeVerifierTrainer.FALSE_SAID))
        assertEquals(listOf("old-guess"), WakeVerifierTrainer.falseClipsToDrop(listOf("old-guess" to false, "older-tapped" to true), 1))
    }

    @Test fun `every other end of a turn labels the clip as before`() {
        fun verdict(real: Boolean, proof: Boolean, score: Float) = WakeVerifierTrainer.clipVerdict(real, proof, tappedAway = false, ownerScore = score)
        // A turn that came to nothing: a guess below 0.80, nothing from 0.80 up (KI-158, the loud car).
        assertEquals(WakeVerifierTrainer.ClipVerdict.NOT_OWNER_GUESS, verdict(false, false, 0.56f))
        assertEquals(WakeVerifierTrainer.ClipVerdict.NOTHING_SURE_OWNER, verdict(false, false, 0.80f))
        assertEquals(WakeVerifierTrainer.ClipVerdict.NOTHING_SURE_OWNER, verdict(false, false, 0.97f))
        // An answer spoken: the owner's from 0.80 up. A clock command done: at any score.
        assertEquals(WakeVerifierTrainer.ClipVerdict.OWNER, verdict(true, false, 0.85f))
        assertEquals(WakeVerifierTrainer.ClipVerdict.NOTHING_LOW_SCORE, verdict(true, false, 0.70f))
        assertEquals(WakeVerifierTrainer.ClipVerdict.OWNER, verdict(true, true, 0.30f))
        // No profile on the phone, so no score: labelled by the outcome alone.
        assertEquals(WakeVerifierTrainer.ClipVerdict.OWNER, verdict(true, false, -1f))
        assertEquals(WakeVerifierTrainer.ClipVerdict.NOT_OWNER_GUESS, verdict(false, false, -1f))
    }

    @Test
    fun theSecondLookTakesTheOwnersOwnClipsBackOutOfTheNegatives() {
        val owner = cloud(40, 1f, 0.3f, 21)
        val builtIn = cloud(110, -1f, 0.3f, 22)
        // What the app filed "not the owner" by itself: thirty room sounds, and ten wakes of
        // the owner's that a turn with no question, or a sure and wrong profile, put there.
        val room = cloud(30, -1f, 0.3f, 23)
        val wronglyFiled = cloud(10, 1f, 0.3f, 24)
        val likeOwner = WakeVerifierTrainer.secondLook(owner, builtIn, room + wronglyFiled)
        assertEquals(40, likeOwner.size)
        assertEquals("room sounds stay negatives", 0, likeOwner.take(30).count { it })
        assertEquals("the owner's clips are taken back out", 10, likeOwner.drop(30).count { it })
        // Nothing to judge by, or nothing to judge: nothing is taken out.
        assertEquals(0, WakeVerifierTrainer.secondLook(owner, emptyList(), room).count { it })
        assertEquals(0, WakeVerifierTrainer.secondLook(owner, builtIn, emptyList()).size)
    }

    @Test
    fun pastTheCapTheOldestGuessesGoAndTheOwnersNoStays() {
        val clips = listOf("20261201-100000-0.9" to false, "20261202-100000-0.9" to true, "20261203-100000-0.9" to false,
            "20261204-100000-0.9" to false, "20261205-100000-0.9" to false)
        assertEquals(emptyList<String>(), WakeVerifierTrainer.falseClipsToDrop(clips, 5))
        // Two over: the two oldest guesses, not the older clip the owner said No to.
        assertEquals(listOf("20261201-100000-0.9", "20261203-100000-0.9"), WakeVerifierTrainer.falseClipsToDrop(clips, 3))
        // Only when the guesses are gone does a No go.
        assertEquals(5, WakeVerifierTrainer.falseClipsToDrop(clips, 0).size)
        assertEquals("20261202-100000-0.9", WakeVerifierTrainer.falseClipsToDrop(clips, 0).last())
    }

    // ── how the sound ran up to a detection (KI-190) ──

    /** 16 kHz sound in pieces: each piece is seconds and a loudness (0 is the room's hush).
     *  A loud piece is broken like syllables, 150 ms on and 50 ms off. */
    private fun sound(vararg pieces: Pair<Float, Float>, seed: Int = 7): FloatArray {
        val r = Random(seed)
        val out = ArrayList<Float>()
        for ((secs, loud) in pieces) {
            val n = (secs * 16000).toInt()
            for (k in 0 until n) {
                val inSyllable = (k % 3200) < 2400
                val amp = if (loud > 0f && inSyllable) loud else 0.0005f
                out.add((r.nextFloat() * 2f - 1f) * amp)
            }
        }
        return out.toFloatArray()
    }

    @Test fun `a wake said after a pause is a short run with quiet before it`() {
        val li = WakeVerifierTrainer.leadIn(sound(2.5f to 0f, 0.6f to 0.2f, 0.1f to 0f))!!
        assertEquals(0.6f, li.run, 0.1f)
        assertTrue("pause ${li.pause}", li.pause >= 2.3f)
        assertEquals(0f, li.lead, 0.01f)
    }

    @Test fun `the same sounds in the middle of talking are one long run`() {
        val li = WakeVerifierTrainer.leadIn(sound(3.1f to 0.2f, 0.1f to 0f))!!
        assertTrue("run ${li.run}", li.run >= 3.0f)
        assertEquals(0f, li.pause, 0.01f)
        assertTrue("lead ${li.lead}", li.lead >= 0.7f)
    }

    @Test fun `talk, a half second of quiet, then the wake`() {
        val li = WakeVerifierTrainer.leadIn(sound(2.0f to 0.2f, 0.5f to 0f, 0.6f to 0.2f, 0.1f to 0f))!!
        assertEquals(0.6f, li.run, 0.1f)
        assertEquals(0.5f, li.pause, 0.1f)
        assertTrue("lead ${li.lead}", li.lead >= 0.7f)
    }

    @Test fun `a wake counts as the middle of talking when its sound runs past the line`() {
        val afterPause = WakeVerifierTrainer.leadIn(sound(2.5f to 0f, 0.45f to 0.2f, 0.1f to 0f))!!
        val running = WakeVerifierTrainer.leadIn(sound(3.1f to 0.2f, 0.1f to 0f))!!
        val afterShortBreak = WakeVerifierTrainer.leadIn(sound(2.0f to 0.2f, 0.5f to 0f, 0.45f to 0.2f, 0.1f to 0f))!!
        // A longer phrase that only sounds like the wake word. Nothing came before it, which
        // the first rule (2026-12-16) asked about and let through; it runs on all the same.
        val longPhrase = WakeVerifierTrainer.leadIn(sound(2.0f to 0f, 1.0f to 0.2f, 0.1f to 0f))!!
        val line = WakeVerifierTrainer.MidSpeechLine(0.6f, true, "")
        assertEquals(false, WakeVerifierTrainer.midSpeech(afterPause, line))
        assertEquals(true, WakeVerifierTrainer.midSpeech(running, line))
        assertEquals(false, WakeVerifierTrainer.midSpeech(afterShortBreak, line))
        assertEquals(true, WakeVerifierTrainer.midSpeech(longPhrase, line))
        // The line itself. A run is counted in steps of 0.02 s: 0.60 s is not past 0.6 s, 0.62 s is.
        assertEquals(false, WakeVerifierTrainer.midSpeech(WakeVerifierTrainer.LeadIn(30 * 0.02f, 1.5f, 0f), line))
        assertEquals(true, WakeVerifierTrainer.midSpeech(WakeVerifierTrainer.LeadIn(31 * 0.02f, 1.5f, 0f), line))
        // What came before the phrase is not asked about any more: quiet or talk, the run decides.
        assertEquals(true, WakeVerifierTrainer.midSpeech(WakeVerifierTrainer.LeadIn(0.9f, 1.5f, 0f), line))
        assertEquals(false, WakeVerifierTrainer.midSpeech(WakeVerifierTrainer.LeadIn(0.44f, 0.3f, 0.9f), line))
        // A phone where the rule is not used refuses nothing.
        assertEquals(false, WakeVerifierTrainer.midSpeech(running, WakeVerifierTrainer.MidSpeechLine(0.6f, false, "")))
    }

    /** `n` real wakes that read as `run` seconds of sound with `lead` of the lead-in sounding. */
    private fun wakes(n: Int, run: Float, lead: Float = 0f) = List(n) { WakeVerifierTrainer.LeadIn(run + (it % 5) * 0.02f, 1.5f, lead) }

    @Test fun `each phone fits the line to its own real wakes`() {
        // Too few to fit: the rule is not used on this phone yet, and it starts that way.
        assertEquals(false, WakeVerifierTrainer.midSpeechLineFor(wakes(9, 0.45f)).inUse)
        assertEquals(false, WakeVerifierTrainer.midSpeechLineFor(emptyList()).inUse)
        assertEquals(false, WakeVerifierTrainer.midSpeechLine.inUse)
        assertEquals(false, WakeVerifierTrainer.midSpeech(WakeVerifierTrainer.LeadIn(3.0f, 0f, 1.0f)))
        // A phone that was just taught has twenty clips: enough.
        assertTrue(WakeVerifierTrainer.midSpeechLineFor(wakes(20, 0.45f)).inUse)
        // Phones like the three it was measured on, where a real wake reads as about 0.4 s
        // of sound: the general line, 0.6 s.
        val usual = WakeVerifierTrainer.midSpeechLineFor(wakes(40, 0.38f))
        assertTrue(usual.inUse); assertEquals(0.6f, usual.run, 0.001f)
        // A microphone on which the phrase reads longer: the line moves out with it.
        val longer = WakeVerifierTrainer.midSpeechLineFor(wakes(40, 0.9f))
        assertTrue(longer.inUse); assertEquals(1.09f, longer.run, 0.03f)
        assertEquals(0, wakes(40, 0.9f).count { WakeVerifierTrainer.midSpeech(it, longer) })
    }

    @Test fun `a microphone the measure cannot read switches the rule off there`() {
        // Quiet pressed up into sound: every real wake reads as one long run.
        val pumped = WakeVerifierTrainer.midSpeechLineFor(wakes(30, 2.6f, 0.9f))
        assertEquals(false, pumped.inUse)
        // Sound all through the lead-in of most real wakes.
        val noisy = WakeVerifierTrainer.midSpeechLineFor(wakes(30, 0.5f, 0.6f))
        assertEquals(false, noisy.inUse)
    }

    @Test fun `the line never refuses more than one in ten of the phone's own real wakes`() {
        // The OnePlus on 2026-12-17: 70 real wakes, 7 of them over 0.6 s. One in ten: the line holds.
        val onePlus = wakes(63, 0.38f) + wakes(7, 0.7f)
        val held = WakeVerifierTrainer.midSpeechLineFor(onePlus)
        assertTrue(held.inUse); assertEquals(0.6f, held.run, 0.001f)
        assertEquals(7, onePlus.count { WakeVerifierTrainer.midSpeech(it, held) })
        // One more long one and it is over one in ten: the line moves out, 0.2 s at a time.
        val oneMore = wakes(63, 0.38f) + wakes(8, 0.7f)
        val out = WakeVerifierTrainer.midSpeechLineFor(oneMore)
        assertTrue(out.inUse); assertEquals(0.8f, out.run, 0.001f)
        assertEquals(0, oneMore.count { WakeVerifierTrainer.midSpeech(it, out) })
        // An owner who often wakes it on the end of a sentence: 8 of 40 run on for 2 s.
        val mixed = wakes(32, 0.45f) + wakes(8, 2.0f, 0.8f)
        val moved = WakeVerifierTrainer.midSpeechLineFor(mixed)
        assertTrue(moved.inUse)
        assertTrue("line ${moved.run}", moved.run >= 1.9f)
        assertTrue(mixed.count { WakeVerifierTrainer.midSpeech(it, moved) } <= 4)
        // And where they run the whole clip, no line is left: not used.
        val whole = wakes(32, 0.45f) + wakes(8, 3.1f, 0.9f)
        assertEquals(false, WakeVerifierTrainer.midSpeechLineFor(whole).inUse)
    }

    @Test fun `a far voice reads like a near one`() {
        val near = WakeVerifierTrainer.leadIn(sound(2.5f to 0f, 0.6f to 0.3f, 0.1f to 0f))!!
        val far = WakeVerifierTrainer.leadIn(sound(2.5f to 0f, 0.6f to 0.01f, 0.1f to 0f))!!
        assertEquals(near.run, far.run, 0.05f)
        assertEquals(near.pause, far.pause, 0.05f)
    }

    @Test fun `no sound, or under a second of it, gives no measure`() {
        assertEquals(null, WakeVerifierTrainer.leadIn(FloatArray(16000 * 3)))
        assertEquals(null, WakeVerifierTrainer.leadIn(sound(0.5f to 0.2f)))
    }

    @Test fun `the microphone's chunks give the same measure as the clip made of them`() {
        val pcm = sound(2.5f to 0f, 0.6f to 0.2f, 0.1f to 0f)
        val chunks = pcm.toList().chunked(1280).map { c -> ShortArray(c.size) { (c[it] * 32768f).toInt().toShort() } }
        val a = WakeVerifierTrainer.leadIn(pcm)!!
        val b = WakeVerifierTrainer.leadIn(chunks)!!
        assertEquals(a.run, b.run, 0.021f)
        assertEquals(a.pause, b.pause, 0.021f)
    }

    @Test fun `the listening notification of an unfinished teaching gives the count and what to do`() {
        assertEquals("Teaching \"Hey Zynk\" is not finished: 30 of 40. Tap to go on.", WakeVerifierTrainer.teachingNotice(30, 40))
        assertEquals("Teaching \"Hey Zynk\" is not finished: 0 of 20. Tap to go on.", WakeVerifierTrainer.teachingNotice(0, 20))
    }
}
