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
}
