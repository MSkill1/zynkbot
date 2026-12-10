package ai.containai.zynkbot

import java.io.File

/**
 * A text the page hands over to be sent as a file through the system's share sheet: a
 * problem report, or a sealed copy of a conversation (2026-12-09).
 *
 * It is written into the app's cache, which no other app and no linked device can see. The
 * phone's Zynkbot folder would not do: linked devices can list it. From the cache the file
 * leaves the phone only to where the person sends it.
 */
object SharedTextFile {
    private const val DAY_MS = 24L * 60 * 60 * 1000

    /** Letters, digits, dot, dash and underscore; no folders; never empty. */
    fun safeName(name: String): String {
        val last = name.substringAfterLast('/').substringAfterLast('\\')
        val kept = last
            .filter { (it.code < 128 && it.isLetterOrDigit()) || it == '.' || it == '-' || it == '_' }
            .trim('.')
            .take(120)
        return if (kept.isEmpty()) "zynkbot.txt" else kept
    }

    /**
     * Writes [text] to `<cache>/shared/<name>` and returns the file. Files put there more
     * than a day before are removed: by then they were sent or given up on. A younger one
     * is left, since the app it was sent to may still be reading it.
     */
    fun write(cacheDir: File, name: String, text: String, now: Long = System.currentTimeMillis()): File {
        val dir = File(cacheDir, "shared")
        dir.mkdirs()
        dir.listFiles()?.filter { it.isFile && now - it.lastModified() > DAY_MS }?.forEach { it.delete() }
        val f = File(dir, safeName(name))
        f.writeText(text, Charsets.UTF_8)
        return f
    }
}
