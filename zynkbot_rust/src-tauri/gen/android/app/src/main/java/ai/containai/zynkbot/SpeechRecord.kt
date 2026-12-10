package ai.containai.zynkbot

import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.max

/**
 * What the speech engine did with one spoken answer, for the log: how many sentences it
 * was handed, how many it began and finished, its error codes, and how much sound it made
 * and how loud.
 *
 * Kept because twice on 2026-12-09 an answer was shown in the app and not heard (KI-163),
 * and nothing recorded whether the engine made no sound, or made sound that went nowhere.
 * No words are kept: counts, times and levels only, so the line can go into the file a
 * problem report carries.
 */
internal class SpeechRecord(private val now: () -> Long = { System.nanoTime() / 1_000_000 }) {
    private val began = now()
    private var handed = 0
    private var refused = 0
    private var begun = 0
    private var finished = 0
    private var cut = 0
    private val errors = mutableListOf<Int>()
    private var firstSoundMs = -1L
    private var rate = 0
    private var channels = 1
    private var pcm16 = false
    private var bytes = 0L
    private var peak = 0

    /** A sentence was given to the engine: [accepted] is what speak() answered. */
    @Synchronized fun handed(accepted: Boolean) { if (accepted) handed++ else refused++ }
    @Synchronized fun begun() { begun++ }
    @Synchronized fun finished() { finished++ }
    /** Ended by a stop, not by reaching its end. */
    @Synchronized fun cut() { cut++ }
    @Synchronized fun error(code: Int) { errors.add(code) }

    /** The shape of the sound the engine is about to make. */
    @Synchronized fun format(sampleRate: Int, isPcm16: Boolean, channelCount: Int) {
        rate = sampleRate; pcm16 = isPcm16; channels = max(1, channelCount)
    }

    /** A piece of the sound itself, as the engine hands it on to be played. */
    @Synchronized fun audio(chunk: ByteArray) {
        if (chunk.isEmpty()) return
        if (firstSoundMs < 0) firstSoundMs = now() - began
        bytes += chunk.size
        if (!pcm16) return
        var i = 0
        while (i + 1 < chunk.size) {
            val v = abs(((chunk[i + 1].toInt() shl 8) or (chunk[i].toInt() and 0xFF)).toShort().toInt())
            if (v > peak) peak = v
            i += 2
        }
    }

    /** True when the engine was handed something and gave back no sound at all. */
    @Synchronized fun silent(): Boolean = handed > 0 && bytes == 0L

    @Synchronized fun summary(): String {
        val s = StringBuilder()
        s.append("$handed ${if (handed == 1) "sentence" else "sentences"} handed to the engine, $begun begun, $finished finished")
        if (refused > 0) s.append(", $refused refused")
        if (cut > 0) s.append(", $cut cut short")
        if (errors.isNotEmpty()) s.append(", error codes ${errors.joinToString(" ")}")
        if (bytes == 0L) {
            s.append(if (handed > 0) "; the engine made no sound" else "; nothing to say")
        } else {
            val seconds = if (rate > 0 && pcm16) bytes / (rate.toDouble() * channels * 2) else -1.0
            s.append("; the engine made ")
            s.append(if (seconds >= 0) "%.1f s of sound".format(java.util.Locale.US, seconds) else "${bytes / 1024} KB of sound")
            if (pcm16) s.append(if (peak > 0) ", peak %.0f dBFS".format(java.util.Locale.US, 20 * log10(peak / 32768.0)) else ", all of it silence")
            s.append(", the first $firstSoundMs ms after the answer began")
        }
        s.append(", ${now() - began} ms in all")
        return s.toString()
    }
}
