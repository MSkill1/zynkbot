package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The arithmetic of the reply-volume raise; the AudioManager calls are not tested here. */
class ReplyVolumeTest {
    @Test fun `a muted or quiet phone is raised to seven tenths of the range`() {
        assertEquals(11, ReplyVolume.raiseTo(0, 15))
        assertEquals(11, ReplyVolume.raiseTo(8, 15))   // the middle, where the raise stopped until 2026-12-19
        assertEquals(11, ReplyVolume.raiseTo(10, 15))
        assertEquals(18, ReplyVolume.raiseTo(3, 25))   // the Pixel's 25 steps
        assertEquals(7, ReplyVolume.raiseTo(0, 10))
    }

    @Test fun `a volume at or above seven tenths is left alone`() {
        assertNull(ReplyVolume.raiseTo(11, 15))
        assertNull(ReplyVolume.raiseTo(15, 15))
        assertNull(ReplyVolume.raiseTo(18, 25))
    }

    @Test fun `a stream with no range is left alone`() {
        assertNull(ReplyVolume.raiseTo(0, 0))
    }

    @Test fun `the old volume comes back when nobody touched it`() {
        assertEquals(2, ReplyVolume.restoreTo(before = 2, raisedTo = 8, now = 8))
        assertEquals(0, ReplyVolume.restoreTo(before = 0, raisedTo = 8, now = 8))
    }

    @Test fun `a volume changed during the reply is kept`() {
        assertNull(ReplyVolume.restoreTo(before = 2, raisedTo = 8, now = 11))   // turned up
        assertNull(ReplyVolume.restoreTo(before = 2, raisedTo = 8, now = 5))    // turned down
    }
}
