package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The phone's own speech detector for the OpenAI dictation, and the way a turn is started
 * and ended on the transcription service's word when the detector hears nothing.
 *
 * Pixel, 2026-12-09: five turns in one afternoon were dropped before any model saw them.
 * Each had listened the whole eight seconds and closed with an empty clip, while the
 * service had signalled speech a second in. The wake word had measured -46 to -49 dBFS on
 * those turns, about 100 to 130 in these units, at or under the detector's floor of 120.
 */
class EndpointerTest {
    private val rate = MicStream.SAMPLE_RATE
    private val chunk = rate * 80 / 1000                      // 80 ms, as the microphone delivers it

    /** A chunk whose RMS is exactly [level]. */
    private fun at(level: Int) = ShortArray(chunk) { i -> (if (i % 2 == 0) level else -level).toShort() }

    /** Feeds [ms] of sound at [level]; true as soon as the detector says the recording is complete. */
    private fun feed(e: OpenAiDictation.Endpointer, level: Int, ms: Int): Boolean {
        repeat(ms / 80) { if (e.feed(at(level), chunk)) return true }
        return false
    }
    private fun endpointer(timers: Boolean = true) = OpenAiDictation.Endpointer(timers) { }

    @Test fun `a voice across the room never starts the detector, and the clip is empty`() {
        val e = endpointer()
        assertFalse(feed(e, 30, 1000))                        // the room
        assertTrue("it gives up after eight seconds", speak(e, 110, 8000))
        assertEquals(0, e.result().size)
    }

    /** Speech as a detector meets it: two loud chunks, then the gap between syllables. A
     *  steady tone is read as the room's own noise, which is right for a fan and wrong here. */
    private fun speak(e: OpenAiDictation.Endpointer, loud: Int, ms: Int, gap: Int = 30): Boolean {
        repeat(ms / 80) { i -> if (e.feed(at(if (i % 3 == 2) gap else loud), chunk)) return true }
        return false
    }

    @Test fun `a voice at ordinary loudness starts it and two seconds of quiet end it`() {
        val e = endpointer()
        assertFalse(feed(e, 30, 1000))
        assertFalse(speak(e, 900, 2000))
        assertFalse("already started: the service's word changes nothing", e.startNow())
        assertFalse(e.endsOutside)
        // A pause to think does not end the question (1.2 s did until 2026-12-19), and the
        // quiet is counted anew after it.
        assertFalse("a pause of a second and a half ended the question", feed(e, 30, 1600))
        assertEquals("a pause is not counted until the person goes on", 80L, e.longestPauseMs)
        assertFalse(speak(e, 900, 800))
        // The pause the person talked through is on record, for the wake log's closing line.
        assertEquals(1600L, e.longestPauseMs)
        assertFalse(feed(e, 30, 1600))
        assertTrue(feed(e, 30, 480))
        assertEquals("the quiet that ends the question is not a pause inside it", 1600L, e.longestPauseMs)
        assertTrue(e.result().isNotEmpty())
    }

    @Test fun `started on the service's word, the quiet voice is kept from before its first word`() {
        val e = endpointer()
        assertFalse(feed(e, 30, 1000))
        assertFalse(speak(e, 110, 400))
        assertTrue(e.startNow())
        assertFalse("only once", e.startNow())
        assertFalse(speak(e, 110, 3000))
        // Half a second from before the start and the 3 seconds since, as 16-bit samples.
        val ms = e.result().size / 2 * 1000L / rate
        assertTrue("kept ${ms} ms", ms in 3400..3600)
    }

    @Test fun `when the service says when the speech is over, quiet by the phone's measure ends nothing`() {
        val e = endpointer()
        feed(e, 30, 1000)
        assertTrue(e.startNow())
        assertTrue(e.endsOutside)
        assertFalse(speak(e, 110, 2000))
        assertFalse("three seconds the phone calls quiet", feed(e, 30, 3000))
        // A stream that has died hands the ending back: the quiet already counted ends it at once.
        e.endsOutside = false
        assertTrue(feed(e, 30, 160))
    }

    // ── When a turn the service started is over ─────────────────────────────

    private fun ear() = OpenAiDictation.ServiceEar(graceMs = 3000, waitMs = 8000)

    @Test fun `a turn the service started ends when it says the speech stopped and has words for it`() {
        val e = ear()
        e.speechStarted(startedTurn = true)
        assertTrue(e.started)
        assertFalse("no words yet: the stop alone ends nothing", e.speechStopped(3200))
        assertFalse(e.nothingSaid(3900))
        assertTrue("the words arrive a moment later", e.wordsArrived())
    }

    @Test fun `words that arrive before the stop wait for it`() {
        val e = ear()
        e.speechStarted(startedTurn = true)
        assertFalse("still speaking", e.wordsArrived())
        assertTrue(e.speechStopped(4100))
    }

    @Test fun `a pause the person talks through does not end the turn on the first part's words`() {
        val e = ear()
        e.speechStarted(startedTurn = true)
        assertFalse(e.speechStopped(2500))
        e.speechStarted(startedTurn = false)        // talking again before the first words came back
        assertFalse(e.wordsArrived())
        assertTrue(e.speechStopped(6000))
    }

    @Test fun `a noise the service takes for speech ends nothing, and the person can still speak`() {
        val e = ear()
        e.speechStarted(startedTurn = true)         // a cough, one second in
        assertFalse(e.speechStopped(2200))
        // No words for it. The usual eight seconds for speech to start are not used up yet.
        assertFalse(e.nothingSaid(5200))
        assertFalse(e.nothingSaid(5900))
        e.speechStarted(startedTurn = false)        // the question, six seconds in
        assertFalse(e.nothingSaid(9000))            // speaking: no stop is pending
        assertFalse(e.speechStopped(9500))
        assertTrue(e.wordsArrived())
    }

    @Test fun `speech with no words, and the wait used up, closes the turn as nothing said`() {
        val e = ear()
        e.speechStarted(startedTurn = true)
        assertFalse(e.speechStopped(6000))
        assertFalse("the words may still be on their way", e.nothingSaid(8500))
        assertTrue(e.nothingSaid(9000))
        // Never before the eight seconds, however long ago the stop was.
        val early = ear()
        early.speechStarted(startedTurn = true)
        assertFalse(early.speechStopped(1500))
        assertFalse(early.nothingSaid(7900))
        assertTrue(early.nothingSaid(8000))
    }

    @Test fun `a turn the phone's own detector started is not the service's to end`() {
        val e = ear()
        e.speechStarted(startedTurn = false)
        assertFalse(e.started)
        assertFalse(e.speechStopped(3000))
        assertFalse(e.wordsArrived())
        assertFalse(e.nothingSaid(20_000))
    }

    @Test fun `the thirty second cap ends a recording whoever started it`() {
        val e = endpointer()
        assertTrue(e.startNow())
        assertFalse(speak(e, 110, 29_000))
        assertTrue(speak(e, 110, 2000))
    }

    @Test fun `the mic button keeps everything and is not started from outside`() {
        val e = endpointer(timers = false)
        assertFalse(e.startNow())
        assertFalse(feed(e, 30, 2000))
        assertEquals(2000L, e.result().size / 2 * 1000L / rate)
    }
}
