package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class SharedTextFileTest {
    @Test fun a_name_cannot_leave_its_folder_and_is_never_empty() {
        assertEquals("zynkbot-report-2026-12-09-1954.txt", SharedTextFile.safeName("zynkbot-report-2026-12-09-1954.txt"))
        assertEquals("passwd", SharedTextFile.safeName("../../etc/passwd"))
        assertEquals("evilname.json", SharedTextFile.safeName("C:\\Users\\x\\evil name!.json"))
        assertEquals("zynkbot.txt", SharedTextFile.safeName(""))
        assertEquals("zynkbot.txt", SharedTextFile.safeName("..."))
        assertEquals(120, SharedTextFile.safeName("a".repeat(400)).length)
    }

    @Test fun the_file_holds_the_text_and_sits_in_the_cache_only() {
        val cache = File(System.getProperty("java.io.tmpdir"), "zynk-shared-${System.nanoTime()}")
        try {
            val f = SharedTextFile.write(cache, "parking-2026-12-09T19-54-00.zynkseal.json", "{\"format\":\"zynkbot-seal/1\"}")
            assertEquals(File(File(cache, "shared"), "parking-2026-12-09T19-54-00.zynkseal.json"), f)
            assertEquals("{\"format\":\"zynkbot-seal/1\"}", f.readText())
        } finally { cache.deleteRecursively() }
    }

    @Test fun a_file_of_more_than_a_day_ago_is_removed_and_a_younger_one_is_left() {
        val cache = File(System.getProperty("java.io.tmpdir"), "zynk-shared-${System.nanoTime()}")
        try {
            val now = 1_800_000_000_000L
            val old = SharedTextFile.write(cache, "old.txt", "old", now)
            old.setLastModified(now - 25L * 60 * 60 * 1000)
            val young = SharedTextFile.write(cache, "young.txt", "young", now)
            young.setLastModified(now - 60L * 60 * 1000)
            // The first write of "young" already ran the tidy, with "old" aged: check, then write a third.
            assertFalse(old.exists())
            val third = SharedTextFile.write(cache, "third.txt", "third", now)
            assertTrue(young.exists())
            assertTrue(third.exists())
        } finally { cache.deleteRecursively() }
    }
}
