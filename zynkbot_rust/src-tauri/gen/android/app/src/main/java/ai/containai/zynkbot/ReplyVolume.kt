package ai.containai.zynkbot

import android.content.Context
import android.media.AudioManager

/**
 * Makes a spoken hands-free reply audible. The reply plays on the media stream, like
 * the chimes (see WakeWordService.playTone), so a phone whose media volume was last
 * turned down for a video answers "Hey Zynk" in a whisper or not at all (Matt,
 * 2026-12-17). For the length of one reply the media volume is raised to seven tenths of
 * its range if it is below that, and put back afterwards. (To the middle of the range
 * until 2026-12-19; Matt: "raise the default ... to like 70% volume".)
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

    /** The index to raise to, or null when the volume is already at or above seven
     *  tenths of the range, rounded up (11 of 15, 18 of 25). */
    fun raiseTo(current: Int, max: Int): Int? {
        if (max <= 0) return null
        val level = (max * 7 + 9) / 10
        return if (current < level) level else null
    }

    /** The index to put back after the reply, or null when the volume is no longer
     *  where the raise left it (the user moved it, or the output device changed). */
    fun restoreTo(before: Int, raisedTo: Int, now: Int): Int? = if (now == raisedTo) before else null

    /** How the system ranks this app at this moment (100 is the app on screen, 125 a
     *  foreground service; larger is further back). Logged with each raise, because a
     *  phone may honor a volume change only from an app that ranks high enough. */
    private fun standing(): String = try {
        val s = android.app.ActivityManager.RunningAppProcessInfo()
        android.app.ActivityManager.getMyMemoryState(s)
        "app standing ${s.importance}"
    } catch (_: Exception) { "app standing not known" }

    /** One reply's hold on the volume: raise() before the first words, release() when
     *  the reply is over. Both are safe to call more than once, and release() without
     *  a raise does nothing. */
    class Hold(context: Context) {
        private val am = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        private var before = -1
        private var raisedTo = -1

        @Synchronized fun raise() {
            if (raisedTo >= 0) return
            val am = am ?: run { WakeLog.w(TAG, "Media volume not raised: no audio service"); return }
            try {
                if (am.isVolumeFixed) { WakeLog.i(TAG, "Media volume not raised: this output has a fixed volume"); return }
                val now = am.getStreamVolume(STREAM)
                val max = am.getStreamMaxVolume(STREAM)
                val to = raiseTo(now, max)
                if (to == null) { WakeLog.i(TAG, "Media volume $now of $max: loud enough, not raised"); return }
                am.setStreamVolume(STREAM, to, 0)
                // What the phone accepted, which is not always what was asked for.
                val got = am.getStreamVolume(STREAM)
                if (got == now) {
                    // Every line here goes to the wake log since 2026-12-20: on the OnePlus
                    // (Android 16) three answers of six were spoken at the old volume, the
                    // audio service had no record of a request, and the reason had gone to
                    // logcat only, which keeps minutes.
                    WakeLog.i(TAG, "Media volume not raised: asked for $to, the phone left it at $now (${standing()})")
                    return
                }
                before = now
                raisedTo = got
                WakeLog.i(TAG, "Media volume $now -> $got for the reply (${standing()})")
            } catch (e: Exception) {
                WakeLog.w(TAG, "Could not raise the media volume: ${e.javaClass.simpleName}: ${e.message} (${standing()})")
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
                    val got = am.getStreamVolume(STREAM)
                    if (got == back) WakeLog.i(TAG, "Media volume back to $back")
                    else WakeLog.w(TAG, "Media volume not put back: asked for $back, the phone left it at $got (${standing()})")
                } else {
                    WakeLog.i(TAG, "Media volume left at $now: it was changed during the reply")
                }
            } catch (e: Exception) {
                WakeLog.w(TAG, "Could not put the media volume back: ${e.javaClass.simpleName}: ${e.message}")
            } finally {
                raisedTo = -1
            }
        }
    }
}
