package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * A locked phone shows its lock screen, never the app (issue 37, 2026-12-19). Only the
 * timer's Stop page may show over the lock screen. The sources are read as they are in
 * the tree, so a line that brings the old behaviour back fails here.
 */
class LockScreenTest {
    private fun main(path: String): File =
        listOf(File("src/main/$path"), File("app/src/main/$path")).first { it.exists() }

    /** A file's lines without its comments, so that a comment may name what is forbidden. */
    private fun code(f: File): String = f.readLines()
        .filterNot { val l = it.trim(); l.startsWith("//") || l.startsWith("*") || l.startsWith("/*") }
        .joinToString("\n")

    @Test fun onlyTheStopPageAsksToShowOverTheLockScreen() {
        val asking = main("java/ai/containai/zynkbot").listFiles { f -> f.name.endsWith(".kt") }!!
            .filter { f -> code(f).let { it.contains("setShowWhenLocked(true)") || it.contains("FLAG_SHOW_WHEN_LOCKED") } }
            .map { it.name }
        assertEquals(listOf("TimerStopActivity.kt"), asking)
    }

    @Test fun inTheManifestOnlyTheStopPageHasIt() {
        val m = main("AndroidManifest.xml").readText()
        assertEquals(1, Regex("android:showWhenLocked=\"true\"").findAll(m).count())
        val stop = m.substringAfter("android:name=\".TimerStopActivity\"").substringBefore("/>")
        assertTrue(stop.contains("android:showWhenLocked=\"true\""))
    }
}
