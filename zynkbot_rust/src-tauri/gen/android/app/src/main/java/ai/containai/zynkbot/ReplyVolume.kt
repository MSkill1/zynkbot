package ai.containai.zynkbot

import android.content.Context
import android.media.AudioManager
import android.util.Log

/**
 * Makes a spoken hands-free reply audible. The reply plays on the media stream, like
 * the chimes (see WakeWordService.playTone), so a phone whose media volume was last
 * turned down for a video answers "Hey Zynk" in a whisper or not at all (Matt,
 * 2026-12-17). For the length of one reply the media volume is raised to the middle of
 * its range if it is below that, and put back afterwards.
 *
 * Raised when the first sentence is about to be spoken, not at the wake: a false
 * trigger, or a transcript the model dismisses (NO_QUERY), says nothing and so changes
 * nothing. Put back only if the volume is still where this left it: someone who
 * pressed a volume key during the reply keeps what they chose.
 *
 * On by default; the Voice settings switch "Raise the volume for spoken answers"
 * (MainActivity.raiseReplyVolume) turns it off.
 */
object ReplyVolume {
    private const val TAG = "ReplyVolume"
    private const val STREAM = AudioManager.STREAM_MUSIC

    /** The index to raise to, or null when the volume is already at or above the
     *  middle of the range (8 of 15, 13 of 25). */
    fun raiseTo(current: Int, max: Int): Int? {
        if (max <= 0) return null
        val mid = (max + 1) / 2
        return if (current < mid) mid else null
    }

    /** The index to put back after the reply, or null when the volume is no longer
     *  where the raise left it (the user moved it, or the output device changed). */
    fun restoreTo(before: Int, raisedTo: Int, now: Int): Int? = if (now == raisedTo) before else null

    /** One reply's hold on the volume: raise() before the first words, release() when
     *  the reply is over. Both are safe to call more than once, and release() without
     *  a raise does nothing. */
    class Hold(context: Context) {
        private val am = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        private var before = -1
        private var raisedTo = -1

        @Synchronized fun raise() {
            if (raisedTo >= 0) return
            val am = am ?: return
            try {
                if (am.isVolumeFixed) return
                val now = am.getStreamVolume(STREAM)
                val to = raiseTo(now, am.getStreamMaxVolume(STREAM)) ?: return
                am.setStreamVolume(STREAM, to, 0)
                // What the phone accepted, which is not always what was asked for.
                val got = am.getStreamVolume(STREAM)
                if (got == now) return
                before = now
                raisedTo = got
                Log.i(TAG, "Media volume $now -> $got for the reply")
            } catch (e: Exception) {
                Log.w(TAG, "Could not raise the media volume: ${e.message}")
            }
        }

        @Synchronized fun release() {
            if (raisedTo < 0) return
            val am = am ?: return
            try {
                val now = am.getStreamVolume(STREAM)
                val back = restoreTo(before, raisedTo, now)
                if (back != null) {
                    am.setStreamVolume(STREAM, back, 0)
                    Log.i(TAG, "Media volume back to $back")
                } else {
                    Log.i(TAG, "Media volume left at $now: it was changed during the reply")
                }
            } catch (e: Exception) {
                Log.w(TAG, "Could not put the media volume back: ${e.message}")
            } finally {
                raisedTo = -1
            }
        }
    }
}
