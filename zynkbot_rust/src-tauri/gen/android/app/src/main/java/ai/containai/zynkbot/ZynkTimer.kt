package ai.containai.zynkbot

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import org.json.JSONObject
import java.util.Calendar

typealias ReminderEntry = ReminderPlan.Entry

/**
 * Zynkbot's own timer, alarm and stopwatch (branch `timer`, 2026-10-25).
 *
 * Why not the clock app: a timer handed to it with the phone asleep was confirmed
 * aloud and never rang (KI-061, GitHub #29), nothing can ask it how long is left, and
 * neither test phone's clock cancels a running timer from outside. So the deadline is
 * an exact alarm of our own (AlarmManager.setAlarmClock: survives Doze and the process
 * being killed, shows the alarm icon in the status bar) that wakes TimerReceiver, which
 * starts TimerRingService to speak and ring. State lives in SharedPreferences so any
 * process (the app, the wake service, the assistant session) reads the same timer.
 *
 * A third kind since 2026-12-07, the reminder: a to-do task with a time ("walk at 1 pm
 * today", Matt: "a reminder for that with a pop-up that says what the alarm is for").
 * Reminders are not set one by one. Rust hands over the whole list of tasks whose time is
 * ahead (todo.rs, through ZynkNotify.reminders) and syncReminders makes the alarms match
 * it, so ticking a task, taking it off, or a change that arrives by sync needs no code
 * of its own here. A reminder's id is the task's row on this device.
 *
 * One timer, one alarm, one stopwatch at a time (Matt: nobody has needed more).
 * Exact alarms need the "Alarms & reminders" permission on Android 12+; Android 14
 * denies it by default, so when it is missing the timer falls back to the clock app
 * (the pre-2026-10 path) and the Voice page offers the switch.
 */
object ZynkTimer {
    private const val TAG = "ZynkTimer"
    private const val PREFS = "zynk_timer"
    const val CHANNEL_COUNTDOWN = "zynk_timer_v2"   // v1 was IMPORTANCE_LOW and Android 16 folded it into the silent bundle (Matt, 2026-10-25)
    const val CHANNEL_RING = "zynk_timer_ring"
    const val NOTIF_TIMER = 74000      // + id
    const val NOTIF_ALARM = 75000      // + id
    const val NOTIF_RING = 7303
    const val RING_SECONDS = 30            // Matt, 2026-10-25: ring for 30 s, then stop

    const val ACTION_FIRE = "ai.containai.zynkbot.TIMER_FIRE"
    const val ACTION_CANCEL = "ai.containai.zynkbot.TIMER_CANCEL"
    const val ACTION_STOP_RING = "ai.containai.zynkbot.TIMER_STOP_RING"
    /** The ring stopped because it was stopped on another device: nothing is sent back. */
    const val ACTION_STOP_RING_QUIET = "ai.containai.zynkbot.TIMER_STOP_RING_QUIET"
    const val NOTIF_REMINDER = 77000   // + id % 1000: the notice that stays after a reminder has rung
    const val EXTRA_KIND = "kind"          // "timer" | "alarm" | "reminder"

    /** True while TimerRingService is ringing; WakeWordService lets a wake through the
     *  playback gate when the sound is ours, and any wake stops the ring. */
    @Volatile var ringing: Boolean = false
    /** The page's bridge sets this so the chip in the app follows every change. */
    @Volatile var onChanged: (() -> Unit)? = null

    private fun prefs(ctx: Context) = ctx.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private fun alarmManager(ctx: Context) = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
    private fun notifier(ctx: Context) = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    fun canScheduleExact(ctx: Context): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) alarmManager(ctx).canScheduleExactAlarms() else true

    // ── Timers and alarms: several at a time (Matt, 2026-10-25) ────────────────

    data class TimerEntry(val id: Int, val endMs: Long, val totalSeconds: Int)
    data class AlarmEntry(val id: Int, val atMs: Long)
    // A reminder: the task's row, its ring, its words, and for a task that repeats the rings
    // after that one (ReminderPlan.kt, 2026-12-09).

    private fun nextId(ctx: Context): Int {
        val p = prefs(ctx); val n = p.getInt("next_id", 1); p.edit().putInt("next_id", n + 1).apply(); return n
    }
    fun timers(ctx: Context): List<TimerEntry> = try {
        val arr = org.json.JSONArray(prefs(ctx).getString("timers", "[]"))
        (0 until arr.length()).map { arr.getJSONObject(it) }.map { TimerEntry(it.getInt("id"), it.getLong("end"), it.getInt("total")) }.sortedBy { it.endMs }
    } catch (_: Exception) { emptyList() }
    fun alarms(ctx: Context): List<AlarmEntry> = try {
        val arr = org.json.JSONArray(prefs(ctx).getString("alarms", "[]"))
        (0 until arr.length()).map { arr.getJSONObject(it) }.map { AlarmEntry(it.getInt("id"), it.getLong("at")) }.sortedBy { it.atMs }
    } catch (_: Exception) { emptyList() }
    private fun saveTimers(ctx: Context, list: List<TimerEntry>) {
        val arr = org.json.JSONArray(); list.forEach { arr.put(JSONObject().put("id", it.id).put("end", it.endMs).put("total", it.totalSeconds)) }
        prefs(ctx).edit().putString("timers", arr.toString()).apply()
    }
    private fun saveAlarms(ctx: Context, list: List<AlarmEntry>) {
        val arr = org.json.JSONArray(); list.forEach { arr.put(JSONObject().put("id", it.id).put("at", it.atMs)) }
        prefs(ctx).edit().putString("alarms", arr.toString()).apply()
    }

    fun secondsLeft(t: TimerEntry): Int = ((t.endMs - System.currentTimeMillis() + 999) / 1000).toInt().coerceAtLeast(0)

    /** False when exact alarms are not allowed: the caller falls back to the clock app. */
    fun setTimer(ctx: Context, seconds: Int): Boolean {
        if (!canScheduleExact(ctx)) return false
        val t = TimerEntry(nextId(ctx), System.currentTimeMillis() + seconds * 1000L, seconds)
        saveTimers(ctx, timers(ctx) + t)
        schedule(ctx, t.endMs, "timer", t.id)
        showCountdown(ctx, t)
        changed()
        return true
    }

    /** Cancel the timer whose length is `seconds` (0 = the only one, or the soonest when
     *  `any` is set). Returns the cancelled entry, or null. */
    fun cancelTimer(ctx: Context, seconds: Int = 0, any: Boolean = false): TimerEntry? {
        val list = timers(ctx)
        val victim = when {
            seconds > 0 -> list.firstOrNull { it.totalSeconds == seconds }
            list.size == 1 || any -> list.firstOrNull()
            else -> null
        } ?: return null
        removeTimer(ctx, victim)
        return victim
    }
    fun cancelAllTimers(ctx: Context): Int { val l = timers(ctx); l.forEach { removeTimer(ctx, it) }; return l.size }
    private fun removeTimer(ctx: Context, t: TimerEntry) {
        alarmManager(ctx).cancel(firePending(ctx, "timer", t.id))
        notifier(ctx).cancel(NOTIF_TIMER + t.id)
        saveTimers(ctx, timers(ctx).filter { it.id != t.id })
        if (ringing) stopRinging(ctx)
        changed()
    }

    /** Next occurrence of hour:minute. False when exact alarms are not allowed. */
    fun setAlarm(ctx: Context, hour: Int, minute: Int): Boolean {
        if (!canScheduleExact(ctx)) return false
        val cal = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, hour); set(Calendar.MINUTE, minute); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
            if (timeInMillis <= System.currentTimeMillis()) add(Calendar.DAY_OF_YEAR, 1)
        }
        // The same time twice is one alarm.
        alarms(ctx).firstOrNull { it.atMs == cal.timeInMillis }?.let { return true }
        val a = AlarmEntry(nextId(ctx), cal.timeInMillis)
        saveAlarms(ctx, alarms(ctx) + a)
        schedule(ctx, a.atMs, "alarm", a.id)
        showAlarmNotification(ctx, a)
        changed()
        return true
    }

    /** Cancel the alarm at hour:minute (hour < 0 = the only one). Returns it, or null. */
    fun cancelAlarm(ctx: Context, hour: Int = -1, minute: Int = 0): AlarmEntry? {
        val list = alarms(ctx)
        val victim = when {
            hour >= 0 -> list.firstOrNull { val c = Calendar.getInstance().apply { timeInMillis = it.atMs }; c.get(Calendar.HOUR_OF_DAY) == hour && c.get(Calendar.MINUTE) == minute }
                ?: list.firstOrNull { val c = Calendar.getInstance().apply { timeInMillis = it.atMs }; c.get(Calendar.HOUR_OF_DAY) % 12 == hour % 12 && c.get(Calendar.MINUTE) == minute }
            list.size == 1 -> list.first()
            else -> null
        } ?: return null
        removeAlarm(ctx, victim)
        return victim
    }
    private fun removeAlarm(ctx: Context, a: AlarmEntry) {
        alarmManager(ctx).cancel(firePending(ctx, "alarm", a.id))
        notifier(ctx).cancel(NOTIF_ALARM + a.id)
        saveAlarms(ctx, alarms(ctx).filter { it.id != a.id })
        changed()
    }

    // ── Reminders: to-do tasks with a time ──────────────────────────────────────

    /** The numbers of a JSON list, each times [scale]; empty when the list is not there. */
    private fun longs(o: JSONObject, key: String, scale: Long): List<Long> {
        val a = o.optJSONArray(key) ?: return emptyList()
        return (0 until a.length()).map { a.getLong(it) * scale }
    }
    fun reminders(ctx: Context): List<ReminderEntry> = try {
        val arr = org.json.JSONArray(prefs(ctx).getString("reminders", "[]"))
        (0 until arr.length()).map { arr.getJSONObject(it) }.map { ReminderEntry(it.getInt("id"), it.getLong("at"), it.optString("label"), longs(it, "then", 1L), it.optString("say"), it.optString("note")) }
    } catch (_: Exception) { emptyList() }
    private fun saveReminders(ctx: Context, list: List<ReminderEntry>) {
        val arr = org.json.JSONArray()
        list.forEach { r ->
            val o = JSONObject().put("id", r.id).put("at", r.atMs).put("label", r.label)
            if (r.then.isNotEmpty()) o.put("then", org.json.JSONArray().also { a -> r.then.forEach { a.put(it) } })
            if (r.say.isNotEmpty()) o.put("say", r.say)
            if (r.note.isNotEmpty()) o.put("note", r.note)
            arr.put(o)
        }
        prefs(ctx).edit().putString("reminders", arr.toString()).apply()
    }

    /** Make the reminders match the list Rust hands over: `[{"id":12,"name":"Walk","at":1796666400}]`,
     *  `at` in seconds; a task that repeats also has `then`, the rings after that one. Returns
     *  how many are set. Without the "Alarms & reminders" permission the reminder is still
     *  set, as an alarm the system may deliver a few minutes late. */
    @Synchronized
    fun syncReminders(ctx: Context, json: String): Int {
        val now = System.currentTimeMillis()
        val want = try {
            val arr = org.json.JSONArray(json)
            val listed = (0 until arr.length()).map { arr.getJSONObject(it) }.map { ReminderEntry(it.getInt("id"), it.getLong("at") * 1000L, it.optString("name"), longs(it, "then", 1000L), it.optString("say"), it.optString("note")) }
            ReminderPlan.wanted(listed, synchronized(stoppedElsewhere) { stoppedElsewhere.toList() }, now)
        } catch (e: Exception) { Log.w(TAG, "reminders: unreadable list: ${e.message}"); return reminders(ctx).size }
        // What stays, what goes and what is set is worked out in ReminderPlan.plan: a reminder
        // whose time has just come keeps its undelivered alarm for two minutes, and the first
        // hand-over of each run of the app sets every reminder again (KI-135, 2026-12-08: a
        // 9:30 reminder never rang after a build was installed at 9:10; the saved list says
        // what was asked for, not what the system still holds).
        val again = !armedThisRun
        val p = ReminderPlan.plan(reminders(ctx), want, now, again)
        p.cancel.forEach { alarmManager(ctx).cancel(firePending(ctx, "reminder", it.id)) }
        p.schedule.forEach { scheduleReminder(ctx, it) }
        if (again) { armedThisRun = true; if (want.isNotEmpty()) Log.i(TAG, "reminders: ${want.size} set again at the start of this run") }
        if (p.changed) { saveReminders(ctx, p.save); Log.i(TAG, "reminders: ${want.size} set"); changed() }
        return want.size
    }
    @Volatile private var armedThisRun = false

    // ── A ring stopped on one device stops on the others (KI-151, Matt, 2026-12-08: "I stopped
    //    it on one phone, but it kept going off on the other") ──────────────────────────────

    /** The reminder the ring service is ringing for; null for a timer or an alarm, and when quiet. */
    @Volatile var ringingReminder: ReminderEntry? = null
    /** Reminders stopped on another device before this phone's clock reached them. */
    private val stoppedElsewhere = java.util.Collections.synchronizedSet(mutableSetOf<ReminderEntry>())

    /** The ring was stopped by hand here (Stop on the notice or the page, a tap in the app,
     *  "Hey Zynk"): if it was a reminder's, the paired devices are told. Off the main thread:
     *  the call goes out over the network. */
    fun stoppedByHand(ctx: Context) {
        val r = ringingReminder ?: return
        ringingReminder = null
        val app = ctx.applicationContext
        Thread {
            try { ZynkCore.ensureInit(app); ZynkCore.nativeReminderStopped(r.atMs / 1000L, r.label) }
            catch (e: Throwable) { Log.w(TAG, "other devices not told of the stop: ${e.message}") }
        }.start()
    }

    /** Another device says this reminder's ring was stopped there. Ringing here: it stops, and
     *  the notice in the shade stays. Not yet rung here (this clock is a little behind): it
     *  will not ring, and the notice is shown so the reminder is not lost. */
    @Synchronized
    fun reminderStoppedElsewhere(ctx: Context, id: Int) {
        val r = ringingReminder
        if (ringing && r != null && r.id == id) {
            Log.i(TAG, "reminder $id: stopped on another device, stopping the ring here")
            ringingReminder = null
            try { ctx.startService(Intent(ctx, TimerRingService::class.java).setAction(ACTION_STOP_RING_QUIET)) } catch (e: Exception) { Log.w(TAG, "quiet stop: ${e.message}") }
            return
        }
        val now = System.currentTimeMillis()
        val p = reminders(ctx).firstOrNull { it.id == id && kotlin.math.abs(it.atMs - now) < 120_000L } ?: return
        Log.i(TAG, "reminder $id: stopped on another device before it rang here")
        stoppedElsewhere.add(p)
        alarmManager(ctx).cancel(firePending(ctx, "reminder", id))
        // A task that repeats still rings the next time.
        val next = ReminderPlan.following(p, now)
        saveReminders(ctx, reminders(ctx).filter { it.id != id } + listOfNotNull(next))
        if (next != null) scheduleReminder(ctx, next)
        showReminderNotice(ctx, p)
        changed()
    }

    private fun scheduleReminder(ctx: Context, r: ReminderEntry) {
        try {
            if (canScheduleExact(ctx)) schedule(ctx, r.atMs, "reminder", r.id)
            else alarmManager(ctx).setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, r.atMs, firePending(ctx, "reminder", r.id))
        } catch (e: Exception) { Log.w(TAG, "reminder not set: ${e.message}") }
    }

    /** The notice that stays in the shade after the ring has stopped, for a reminder that was not seen. */
    private fun showReminderNotice(ctx: Context, r: ReminderEntry) {
        ensureChannels(ctx)
        val n = NotificationCompat.Builder(ctx, CHANNEL_COUNTDOWN)
            .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
            .setContentTitle("Reminder: ${r.label}")
            .setContentText(if (r.note.isBlank()) clockWords(r.atMs) else "${clockWords(r.atMs)}. ${r.note}")
            .setStyle(if (r.note.isBlank()) null else NotificationCompat.BigTextStyle().bigText("${clockWords(r.atMs)}. ${r.note}"))
            .setAutoCancel(true).setOnlyAlertOnce(true).setSilent(true)
            .setContentIntent(PendingIntent.getActivity(ctx, 0, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            .build()
        try { notifier(ctx).notify(NOTIF_REMINDER + r.id % 1000, n) } catch (e: Exception) { Log.w(TAG, "notify: ${e.message}") }
    }

    // ── Stopwatch ───────────────────────────────────────────────────────────────

    fun stopwatchRunning(ctx: Context): Boolean = prefs(ctx).getLong("sw_start", 0L) > 0L
    fun stopwatchElapsedMs(ctx: Context): Long {
        val p = prefs(ctx)
        val base = p.getLong("sw_elapsed", 0L)
        val start = p.getLong("sw_start", 0L)
        return if (start > 0L) base + (System.currentTimeMillis() - start) else base
    }
    fun startStopwatch(ctx: Context) {
        if (!stopwatchRunning(ctx)) prefs(ctx).edit().putLong("sw_start", System.currentTimeMillis()).apply()
        changed()
    }
    fun stopStopwatch(ctx: Context) {
        if (stopwatchRunning(ctx)) {
            val elapsed = stopwatchElapsedMs(ctx)
            prefs(ctx).edit().putLong("sw_elapsed", elapsed).remove("sw_start").apply()
        }
        changed()
    }
    fun resetStopwatch(ctx: Context) {
        prefs(ctx).edit().remove("sw_elapsed").remove("sw_start").apply()
        changed()
    }

    // ── Firing and ringing ──────────────────────────────────────────────────────

    /** Called by TimerReceiver when the exact alarm goes off. */
    fun onFired(ctx: Context, kind: String, id: Int) {
        var rung: ReminderEntry? = null
        val line = when (kind) {
            "alarm" -> {
                val a = alarms(ctx).firstOrNull { it.id == id }
                if (a != null) { notifier(ctx).cancel(NOTIF_ALARM + a.id); saveAlarms(ctx, alarms(ctx).filter { it.id != id }) }
                "It's ${clockWords(a?.atMs ?: System.currentTimeMillis())}. Your alarm."
            }
            "reminder" -> {
                val r = reminders(ctx).firstOrNull { it.id == id }
                // A task that repeats: its next ring is set here and now, so it rings again even
                // if the app's core does not run before then (ReminderPlan.kt).
                val next = r?.let { ReminderPlan.following(it, System.currentTimeMillis()) }
                saveReminders(ctx, reminders(ctx).filter { it.id != id } + listOfNotNull(next))
                if (next != null) { scheduleReminder(ctx, next); Log.i(TAG, "reminder $id repeats: the next ring is set") }
                if (r == null) { Log.i(TAG, "reminder $id fired but is no longer on the list"); return }
                if (synchronized(stoppedElsewhere) { stoppedElsewhere.any { ReminderPlan.sameRing(it, r) } }) { Log.i(TAG, "reminder $id fired after it was stopped on another device: no ring"); return }
                showReminderNotice(ctx, r)
                rung = r
                ReminderPlan.spoken(r)
            }
            else -> {
                val t = timers(ctx).firstOrNull { it.id == id }
                if (t != null) { notifier(ctx).cancel(NOTIF_TIMER + t.id); saveTimers(ctx, timers(ctx).filter { it.id != id }) }
                "Your ${durationWords(t?.totalSeconds ?: 0)} timer is done."
            }
        }
        changed()
        // An alarm or timer that comes due while a reminder rings does not take the reminder's
        // place: Stop still tells the paired devices about that reminder.
        if (rung != null || !ringing) ringingReminder = rung
        val i = Intent(ctx, TimerRingService::class.java).putExtra("line", line).putExtra(EXTRA_KIND, kind)
        // A reminder shows its task and its notes, whatever line is spoken for it.
        rung?.let { i.putExtra("shown", ReminderPlan.shown(it)).putExtra("note", it.note) }
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) ctx.startForegroundService(i) else ctx.startService(i)
        } catch (e: Exception) { Log.e(TAG, "Could not start the ring service: ${e.message}") }
    }

    fun stopRinging(ctx: Context) {
        try { ctx.startService(Intent(ctx, TimerRingService::class.java).setAction(ACTION_STOP_RING)) } catch (_: Exception) {}
    }

    /** After a reboot alarms are gone: put back the ones still in the future. */
    /** After a boot and after an update of the app (PackageReplacedReceiver): both take every alarm away. */
    fun rescheduleAfterBoot(ctx: Context) {
        val now = System.currentTimeMillis()
        val keepT = timers(ctx).filter { it.endMs > now }
        saveTimers(ctx, keepT); keepT.forEach { schedule(ctx, it.endMs, "timer", it.id); showCountdown(ctx, it) }
        val keepA = alarms(ctx).filter { it.atMs > now }
        saveAlarms(ctx, keepA); keepA.forEach { schedule(ctx, it.atMs, "alarm", it.id); showAlarmNotification(ctx, it) }
        val keepR = ReminderPlan.afterRestart(reminders(ctx), now)
        saveReminders(ctx, keepR); keepR.forEach { scheduleReminder(ctx, it) }
    }

    private fun schedule(ctx: Context, atMs: Long, kind: String, id: Int) {
        val show = PendingIntent.getActivity(ctx, 0, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        alarmManager(ctx).setAlarmClock(AlarmManager.AlarmClockInfo(atMs, show), firePending(ctx, kind, id))
    }

    private fun firePending(ctx: Context, kind: String, id: Int): PendingIntent {
        val i = Intent(ctx, TimerReceiver::class.java).setAction(ACTION_FIRE).putExtra(EXTRA_KIND, kind).putExtra("id", id)
        // A reminder's id is a row of the database, far above a timer's or an alarm's count.
        val code = when (kind) { "alarm" -> 3000 + id; "reminder" -> 1_000_000 + id; else -> 1000 + id }
        return PendingIntent.getBroadcast(ctx, code, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    private fun cancelPending(ctx: Context, kind: String, id: Int): PendingIntent {
        val i = Intent(ctx, TimerReceiver::class.java).setAction(ACTION_CANCEL).putExtra(EXTRA_KIND, kind).putExtra("id", id)
        val code = (if (kind == "alarm") 4000 else 2000) + id
        return PendingIntent.getBroadcast(ctx, code, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    /** Cancel by id, from the notification's Cancel button. */
    fun cancelById(ctx: Context, kind: String, id: Int) {
        if (kind == "alarm") alarms(ctx).firstOrNull { it.id == id }?.let { removeAlarm(ctx, it) }
        else timers(ctx).firstOrNull { it.id == id }?.let { removeTimer(ctx, it) }
    }

    fun ensureChannels(ctx: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = notifier(ctx)
        try { nm.deleteNotificationChannel("zynk_timer_countdown") } catch (_: Exception) {}
        if (nm.getNotificationChannel(CHANNEL_COUNTDOWN) == null) {
            nm.createNotificationChannel(NotificationChannel(CHANNEL_COUNTDOWN, "Zynkbot timer", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "A running timer or a set alarm"; setShowBadge(false); setSound(null, null); enableVibration(false)
            })
        }
        if (nm.getNotificationChannel(CHANNEL_RING) == null) {
            nm.createNotificationChannel(NotificationChannel(CHANNEL_RING, "Zynkbot timer done", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "The timer or alarm going off"; setSound(null, null) // the service plays the sound itself
                lockscreenVisibility = android.app.Notification.VISIBILITY_PUBLIC   // Stop on the lock screen (new installs; the notification sets it too)
            })
        }
    }

    private fun showCountdown(ctx: Context, t: TimerEntry) {
        ensureChannels(ctx)
        val n: Notification = NotificationCompat.Builder(ctx, CHANNEL_COUNTDOWN)
            .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
            .setContentTitle("Zynkbot timer: ${durationWords(t.totalSeconds)}")
            .setContentText("Time left")
            .setUsesChronometer(true).setChronometerCountDown(true).setWhen(t.endMs)
            .setOngoing(true).setOnlyAlertOnce(true).setSilent(true)
            .setContentIntent(PendingIntent.getActivity(ctx, 0, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            .addAction(0, "Cancel", cancelPending(ctx, "timer", t.id))
            .build()
        try { notifier(ctx).notify(NOTIF_TIMER + t.id, n) } catch (e: Exception) { Log.w(TAG, "notify: ${e.message}") }
    }

    private fun showAlarmNotification(ctx: Context, a: AlarmEntry) {
        ensureChannels(ctx)
        val n = NotificationCompat.Builder(ctx, CHANNEL_COUNTDOWN)
            .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
            .setContentTitle("Zynkbot alarm: ${clockWords(a.atMs)}")
            .setOngoing(true).setOnlyAlertOnce(true).setSilent(true)
            .setContentIntent(PendingIntent.getActivity(ctx, 0, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            .addAction(0, "Cancel", cancelPending(ctx, "alarm", a.id))
            .build()
        try { notifier(ctx).notify(NOTIF_ALARM + a.id, n) } catch (e: Exception) { Log.w(TAG, "notify: ${e.message}") }
    }

    // ── State for the page ──────────────────────────────────────────────────────

    fun stateJson(ctx: Context): String = JSONObject().apply {
        put("timers", org.json.JSONArray().also { arr -> timers(ctx).forEach { arr.put(JSONObject().put("id", it.id).put("end", it.endMs).put("total", it.totalSeconds)) } })
        put("alarms", org.json.JSONArray().also { arr -> alarms(ctx).forEach { arr.put(JSONObject().put("id", it.id).put("at", it.atMs)) } })
        put("sw_running", stopwatchRunning(ctx))
        put("sw_elapsed_ms", stopwatchElapsedMs(ctx))
        put("ringing", ringing)
        put("exact_allowed", canScheduleExact(ctx))
    }.toString()

    fun changed() { try { onChanged?.invoke() } catch (_: Exception) {} }

    // ── Words ───────────────────────────────────────────────────────────────────

    /** "ten minutes", "one hour and five minutes", "forty-five seconds". */
    fun durationWords(totalSeconds: Int): String {
        val h = totalSeconds / 3600
        val m = (totalSeconds % 3600) / 60
        val s = totalSeconds % 60
        val parts = mutableListOf<String>()
        if (h > 0) parts += "$h hour" + if (h > 1) "s" else ""
        if (m > 0) parts += "$m minute" + if (m > 1) "s" else ""
        if (s > 0 && h == 0) parts += "$s second" + if (s > 1) "s" else ""
        if (parts.isEmpty()) parts += "0 seconds"
        return parts.joinToString(" and ")
    }

    /** "10 minutes and 25 minutes" */
    fun joinWords(items: List<String>): String = when (items.size) { 0 -> ""; 1 -> items[0]; 2 -> items[0] + " and " + items[1]; else -> items.dropLast(1).joinToString(", ") + " and " + items.last() }

    /** "7 30 AM", "noon" style is overkill: "7:30 AM" read by TTS comes out fine. */
    fun clockWords(atMs: Long): String {
        val c = Calendar.getInstance().apply { timeInMillis = atMs }
        val h = c.get(Calendar.HOUR_OF_DAY); val mi = c.get(Calendar.MINUTE)
        val h12 = if (h % 12 == 0) 12 else h % 12
        val ampm = if (h < 12) "AM" else "PM"
        return if (mi == 0) "$h12 $ampm" else "$h12 ${mi.toString().padStart(2, '0')} $ampm"
    }
}
