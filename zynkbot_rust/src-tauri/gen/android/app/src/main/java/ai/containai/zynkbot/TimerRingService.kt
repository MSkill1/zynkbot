package ai.containai.zynkbot

import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import androidx.core.app.NotificationCompat

/**
 * Speaks the line ("Your ten-minute timer is done.") and rings for up to
 * ZynkTimer.RING_SECONDS, as a short foreground service started by the exact alarm.
 * Stops on the notification's Stop button, on the Stop page over the lock screen
 * (TimerStopActivity, the notification's full-screen intent), on ZynkTimer.stopRinging()
 * (any "Hey Zynk", a tap in the app, the assistant session opening), or when the cap runs out.
 * `shortService` type: no special-use declaration, no extra permission; it is capped
 * at three minutes by the system, far above the 30 s we use.
 */
class TimerRingService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private var player: MediaPlayer? = null
    @Volatile private var stopped = false
    /** A ring (its spoken line, then the tone) is under way. A second timer, alarm or
     *  reminder that comes due meanwhile is shown and joins this ring: until 2026-12-18 it
     *  started a second tone, Stop silenced only the newer one, and the older one rang on
     *  with no Stop anywhere (Matt, both phones, an alarm and a reminder at 9:00). */
    private var ringingNow = false
    @Volatile private var round = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // Stopped by hand: a reminder's ring stops on the paired devices too (KI-151). Stopped
        // because another device said so, or by the cap running out: nothing is sent.
        if (intent?.action == ZynkTimer.ACTION_STOP_RING) { ZynkTimer.stoppedByHand(this); finish(); return START_NOT_STICKY }
        if (intent?.action == ZynkTimer.ACTION_STOP_RING_QUIET) { finish(); return START_NOT_STICKY }
        val line = intent?.getStringExtra("line") ?: "Your timer is done."
        // A reminder with a spoken line of its own still shows the task, and its notes under it.
        val shown = intent?.getStringExtra("shown") ?: line
        val note = intent?.getStringExtra("note").orEmpty().trim()
        ZynkTimer.ensureChannels(this)
        val stop = PendingIntent.getService(this, 21,
            Intent(this, TimerRingService::class.java).setAction(ZynkTimer.ACTION_STOP_RING),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(this, ZynkTimer.CHANNEL_RING)
            .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
            .setContentTitle(shown)
            .setContentText(note.ifEmpty { "Tap Stop" })
            .setStyle(if (note.isEmpty()) null else NotificationCompat.BigTextStyle().bigText(note))
            .setCategory(NotificationCompat.CATEGORY_ALARM)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            // Public: the whole notification, Stop button included, shows on the lock screen
            // and Stop works without unlocking (it starts this service, not an activity).
            // Before 2026-11-27 the default (private) visibility hid it until the phone was
            // unlocked and the app opened (Matt).
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setOngoing(true)
            .addAction(0, "Stop", stop)
            .setContentIntent(PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            // Locked phone: the Stop page comes up over the lock screen (TimerStopActivity),
            // as the Clock app's alarm does. Unlocked and in use: a heads-up notice instead.
            // The lock screen had not shown the notification's Stop button (Matt's Pixel, 2026-12-03).
            .setFullScreenIntent(PendingIntent.getActivity(this, 22,
                Intent(this, TimerStopActivity::class.java).putExtra("line", shown).putExtra("note", note).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE), true)
            .build()
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) startForeground(ZynkTimer.NOTIF_RING, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE)
            else startForeground(ZynkTimer.NOTIF_RING, n)
        } catch (e: Exception) { Log.e(TAG, "startForeground failed: ${e.message}"); stopSelf(); return START_NOT_STICKY }

        ZynkTimer.ringing = true
        ZynkTimer.changed()
        if (ringingNow) {
            // The notification above now shows this one; the ring already under way is its ring too.
            Log.i(TAG, "A second ring came due while one was ringing: shown, one ring kept")
            return START_NOT_STICKY
        }
        ringingNow = true
        stopped = false
        val mine = ++round
        Thread {
            // Say it first, then ring. say() pauses the wake detector while it speaks and
            // re-arms it after, so "Hey Zynk" works during the ring.
            try { NativeVoiceAnswerer.say(this, line, raiseVolume = false) } catch (e: Exception) { Log.w(TAG, "say: ${e.message}") }
            if (!stopped && mine == round) main.post { startRing() }
        }.start()
        main.postDelayed({ if (mine == round) finish() }, (ZynkTimer.RING_SECONDS + 8) * 1000L) // 8 s allowance for the spoken line
        return START_NOT_STICKY
    }

    private fun startRing() {
        // One tone at a time: a second player would have no one to stop it.
        if (stopped || player != null) return
        try {
            val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
                ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
            val p = MediaPlayer()
            p.setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
            p.setDataSource(this, uri)
            p.isLooping = true
            p.prepare()
            p.start()
            player = p
        } catch (e: Exception) { Log.w(TAG, "ring: ${e.message}") }
    }

    private fun finish() {
        if (stopped) return
        stopped = true
        ringingNow = false
        try { player?.stop(); player?.release() } catch (_: Exception) {}
        player = null
        try { NativeVoiceAnswerer.stopSpeaking() } catch (_: Exception) {}
        ZynkTimer.ringing = false
        ZynkTimer.ringingReminder = null
        ZynkTimer.changed()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() { finish(); super.onDestroy() }

    companion object { private const val TAG = "TimerRingService" }
}
