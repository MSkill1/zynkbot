package ai.containai.zynkbot

/**
 * The bookkeeping of the phone's to-do reminders, apart from Android so it can be tested
 * (ZynkTimer carries it out).
 *
 * Rust hands over the tasks that will ring (todo.rs, `due_tasks`), each with its row's
 * number, its words and its next ring. Since 2026-12-09 a task can repeat ("write the blog
 * post every Friday at nine"), and such a task also carries [Entry.then], the rings after
 * that one. The phone sets them one by one: when a ring goes off, the next is set at that
 * moment, so a weekly task rings again even if the app's core did not run in between (the
 * process was restarted without the app's screen, or the phone was restarted). When the
 * core does run, its list is the truth and takes the place of what is here.
 */
object ReminderPlan {
    /** A ring that has just come due may not have been delivered yet: this long it is left alone. */
    const val LATE_MS = 120_000L

    /** [say]: what is spoken when it rings, when the person wrote a line of their own in the
     *  reminder form; [note]: the notes kept with the task, shown on the alarm (2026-12-10). */
    data class Entry(val id: Int, val atMs: Long, val label: String, val then: List<Long> = emptyList(), val say: String = "", val note: String = "")

    /** What the screen shows for a ring: the task. */
    fun shown(r: Entry) = "Reminder: ${r.label.trimEnd('.', ' ')}."

    /** What is said aloud for a ring: the person's own line when there is one, else the task. */
    fun spoken(r: Entry) = r.say.trim().ifEmpty { shown(r) }

    /** What a hand-over comes to: alarms to cancel, alarms to set, the list to keep, and
     *  whether that list differs from the one kept before. */
    data class Plan(val cancel: List<Entry>, val schedule: List<Entry>, val save: List<Entry>, val changed: Boolean)

    /** The same ring of the same task, whatever else is known of it. */
    fun sameRing(a: Entry, b: Entry) = a.id == b.id && a.atMs == b.atMs

    /** The same alarm with the same words: nothing to set again. */
    private fun sameAlarm(a: Entry, b: Entry) = sameRing(a, b) && a.label == b.label && a.say == b.say && a.note == b.note

    /** The ring after this one for a task that repeats: the first of [Entry.then] later than
     *  [afterMs], with the rest behind it. Null for a task that does not repeat, and when the
     *  rings it was told of have run out. */
    fun following(r: Entry, afterMs: Long): Entry? {
        val rest = r.then.dropWhile { it <= afterMs }
        return if (rest.isEmpty()) null else r.copy(atMs = rest.first(), then = rest.drop(1))
    }

    /** What Rust lists, as the phone wants it: times still ahead, without the rings that were
     *  stopped on another device before they rang here. Such a task with one time is left
     *  out; one that repeats moves on to its next ring. */
    fun wanted(listed: List<Entry>, stopped: Collection<Entry>, nowMs: Long): List<Entry> =
        listed.filter { it.atMs > nowMs }.mapNotNull { w -> if (stopped.any { sameRing(it, w) }) following(w, w.atMs) else w }

    /**
     * Make the phone's reminders match the list Rust hands over.
     *
     * [saved] is what the phone holds, [want] what Rust lists (see [wanted]).
     * A reminder whose time has just come is no longer in Rust's list as it was, but its
     * alarm may not have been delivered yet: it stays, uncancelled, until it rings (onFired
     * looks it up to say what it is for). That holds when Rust no longer lists the task at
     * all (a task with one time), and when Rust lists it at the very ring this entry already
     * knew came next (a task that repeats, which onFired sets when this one goes off). A task
     * listed at any other time was given a new time by hand: the old alarm goes.
     * [again]: the first hand-over of this run of the app sets every alarm again, because an
     * update or a force stop takes them all away and leaves the saved list as it was (KI-135).
     */
    fun plan(saved: List<Entry>, want: List<Entry>, nowMs: Long, again: Boolean): Plan {
        val ringing = saved.filter { h ->
            h.atMs <= nowMs && h.atMs > nowMs - LATE_MS && want.none { it.id == h.id && it.atMs != h.then.firstOrNull() }
        }
        val have = saved.filter { h -> ringing.none { it == h } }
        val wanted = want.filter { w -> ringing.none { it.id == w.id } }
        val cancel = have.filter { h -> wanted.none { sameAlarm(it, h) } }
        val schedule = wanted.filter { w -> again || have.none { sameAlarm(it, w) } }
        return Plan(cancel, schedule, wanted + ringing, wanted != have)
    }

    /** After a restart of the phone or an update of the app: what is still ahead, with a
     *  task that repeats moved on to its next ring when the one it held has gone by. */
    fun afterRestart(saved: List<Entry>, nowMs: Long): List<Entry> =
        saved.mapNotNull { if (it.atMs > nowMs) it else following(it, nowMs) }
}
