package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The line written to the log for each spoken answer (KI-163): what the speech engine was
 *  handed, what it did, and how much sound it made. */
class SpeechRecordTest {
    private var clock = 0L
    private fun record() = SpeechRecord { clock }

    /** [ms] of 16-bit sound at 24 kHz, every sample at [level]. */
    private fun sound(ms: Int, level: Int): ByteArray {
        val samples = 24_000 * ms / 1000
        return ByteArray(samples * 2) { i -> if (i % 2 == 0) (level and 0xFF).toByte() else (level shr 8).toByte() }
    }

    @Test fun `an answer that was spoken says how much sound the engine made and how loud`() {
        val r = record()
        r.handed(true); r.handed(true)
        clock = 180
        r.begun(); r.format(24_000, true, 1)
        r.audio(sound(1500, 16_384)); r.finished()
        r.begun(); r.audio(sound(1000, 8_000)); r.finished()
        clock = 3100
        assertFalse(r.silent())
        assertEquals("2 sentences handed to the engine, 2 begun, 2 finished; the engine made 2.5 s of sound, peak -6 dBFS, the first 180 ms after the answer began, 3100 ms in all", r.summary())
    }

    @Test fun `an engine that takes the sentence and makes no sound is told apart from one that was given nothing`() {
        val mute = record()
        mute.handed(true); mute.begun(); mute.finished()
        clock = 900
        assertTrue(mute.silent())
        assertEquals("1 sentence handed to the engine, 1 begun, 1 finished; the engine made no sound, 900 ms in all", mute.summary())
        clock = 0
        val nothing = record()
        clock = 40
        assertFalse(nothing.silent())
        assertEquals("0 sentences handed to the engine, 0 begun, 0 finished; nothing to say, 40 ms in all", nothing.summary())
    }

    @Test fun `refusals, errors and a cut sentence are counted, and sound that is all zeros is called silence`() {
        val r = record()
        r.handed(true); r.handed(false); r.handed(true)
        r.begun(); r.format(24_000, true, 1); r.audio(sound(500, 0)); r.error(-4)
        r.begun(); r.cut()
        clock = 700
        assertEquals("2 sentences handed to the engine, 2 begun, 0 finished, 1 refused, 1 cut short, error codes -4; the engine made 0.5 s of sound, all of it silence, the first 0 ms after the answer began, 700 ms in all", r.summary())
    }

    @Test fun `sound in a shape that is not 16-bit is counted by size and not measured`() {
        val r = record()
        r.handed(true); r.begun(); r.format(22_050, false, 1)
        r.audio(ByteArray(4096) { 100 }); r.finished()
        clock = 300
        assertEquals("1 sentence handed to the engine, 1 begun, 1 finished; the engine made 4 KB of sound, the first 0 ms after the answer began, 300 ms in all", r.summary())
    }
}
