package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SpokenReplyTest {
    @Test fun the_verdict_is_known_with_space_around_it_and_with_words_after_it() {
        assertTrue(SpokenReply.isVerdict("NO_QUERY"))
        assertTrue(SpokenReply.isVerdict("  NO_QUERY\n"))
        assertTrue(SpokenReply.isVerdict("NO_QUERY\n\nThis reads like a broadcast."))
        assertFalse(SpokenReply.isVerdict("There is no query I cannot answer."))
        assertFalse(SpokenReply.isVerdict(""))
    }

    /** KI-166: the words "no query" were spoken because finish took the dropped reply back. */
    @Test fun nothing_is_taken_back_after_the_text_was_dropped() {
        assertEquals("", SpokenReply.atFinish("NO_QUERY", nothingStreamed = true, dropped = true))
        assertEquals("", SpokenReply.atFinish("Four ounces.", nothingStreamed = true, dropped = true))
    }

    @Test fun the_verdict_is_never_taken_even_if_nobody_dropped_it() {
        assertEquals("", SpokenReply.atFinish("NO_QUERY", nothingStreamed = true, dropped = false))
        assertEquals("", SpokenReply.atFinish(" NO_QUERY ", nothingStreamed = true, dropped = false))
    }

    @Test fun a_reply_that_was_not_streamed_is_spoken_whole() {
        assertEquals("Sixteen ounces.", SpokenReply.atFinish("Sixteen ounces.", nothingStreamed = true, dropped = false))
    }

    @Test fun a_reply_already_spoken_as_it_streamed_is_not_said_twice() {
        assertEquals("", SpokenReply.atFinish("Sixteen ounces.", nothingStreamed = false, dropped = false))
    }
}
