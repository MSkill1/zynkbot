package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** KI-195: a web address was spelled out a character at a time, and the Stop went away
 *  sixty seconds into a long answer. */
class SpeechTextTest {
    @Test fun an_address_is_said_as_the_name_of_its_site() {
        assertEquals("It is on example.com today.",
            SpeechText.withoutAddresses("It is on https://www.example.com/news/2026/12/16/a-long-title?utm=x&id=42#top today."))
        assertEquals("See example.org and news.example.com.",
            SpeechText.withoutAddresses("See http://example.org/a and www.news.example.com/b/c."))
    }

    @Test fun the_end_of_the_sentence_survives() {
        assertEquals("The page is example.com.", SpeechText.withoutAddresses("The page is https://example.com."))
        assertEquals("First example.com, then the rest.", SpeechText.withoutAddresses("First https://example.com/a/b, then the rest."))
        assertEquals("Is it example.com?", SpeechText.withoutAddresses("Is it https://EXAMPLE.com:8443/x?"))
    }

    @Test fun an_address_in_brackets_keeps_its_brackets_and_plain_text_is_untouched() {
        assertEquals("the source (example.com) says", SpeechText.withoutAddresses("the source (https://example.com/a/b) says"))
        assertEquals("Two and a half cups. Nothing here is an address, not even http alone.",
            SpeechText.withoutAddresses("Two and a half cups. Nothing here is an address, not even http alone."))
    }

    @Test fun the_wait_lasts_while_the_engine_gives_signs_of_speech() {
        // Ninety seconds into an answer, a sentence finished five seconds ago: keep waiting.
        assertFalse(SpeechWait.givesUp(now = 90_000, started = 0, lastSign = 85_000))
        // Five minutes in, still speaking: keep waiting.
        assertFalse(SpeechWait.givesUp(now = 300_000, started = 0, lastSign = 299_000))
    }

    @Test fun the_wait_ends_after_a_minute_of_nothing_or_at_twenty_minutes() {
        assertTrue(SpeechWait.givesUp(now = 150_000, started = 0, lastSign = 90_000))
        assertTrue(SpeechWait.givesUp(now = 20 * 60_000L, started = 0, lastSign = 20 * 60_000L - 1))
        // A short line of the app's own gives up sooner.
        assertTrue(SpeechWait.givesUp(now = 15_000, started = 0, lastSign = 0, stallMs = 15_000))
    }

    @Test fun a_turn_is_not_stuck_while_its_answer_is_still_being_spoken() {
        val max = 180_000L
        assertFalse(SpeechWait.turnExpired(openMs = 60_000, soundNow = false, turnMaxMs = max))
        assertTrue(SpeechWait.turnExpired(openMs = 181_000, soundNow = false, turnMaxMs = max))
        assertFalse(SpeechWait.turnExpired(openMs = 400_000, soundNow = true, turnMaxMs = max))
        // And not for ever: the longest answer, then it is closed whatever the engine says.
        assertTrue(SpeechWait.turnExpired(openMs = max + SpeechWait.MAX_MS + 1, soundNow = true, turnMaxMs = max))
    }
}
