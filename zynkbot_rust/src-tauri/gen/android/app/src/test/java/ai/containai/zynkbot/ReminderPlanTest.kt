package ai.containai.zynkbot

import ai.containai.zynkbot.ReminderPlan.Entry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The phone's reminders against the list Rust hands over, case by case. Times are in
 *  milliseconds; a "week" here is 700 seconds, longer than the two minutes a late alarm is
 *  given, so the cases read easily. */
class ReminderPlanTest {
    private val week = 700_000L
    private val now = 1_000_000L
    private fun walk(at: Long) = Entry(3, at, "Walk")
    /** A weekly task whose next ring is [at], as Rust lists it: the rings after it follow. */
    private fun blog(at: Long, rings: Int = 4) = Entry(5, at, "Write the blog post", (1..rings).map { at + it * week })

    // ── A task with one time: as before the repeats ─────────────────────────────

    @Test fun `a new reminder is set and kept`() {
        val p = ReminderPlan.plan(emptyList(), listOf(walk(now + 500)), now, again = false)
        assertEquals(listOf(walk(now + 500)), p.schedule)
        assertEquals(listOf(walk(now + 500)), p.save)
        assertTrue(p.cancel.isEmpty())
        assertTrue(p.changed)
    }

    @Test fun `the same list again changes nothing`() {
        val p = ReminderPlan.plan(listOf(walk(now + 500)), listOf(walk(now + 500)), now, again = false)
        assertTrue(p.cancel.isEmpty() && p.schedule.isEmpty())
        assertFalse(p.changed)
    }

    @Test fun `the first hand-over of a run sets every alarm again`() {
        val p = ReminderPlan.plan(listOf(walk(now + 500)), listOf(walk(now + 500)), now, again = true)
        assertEquals(listOf(walk(now + 500)), p.schedule)
        assertFalse(p.changed)
    }

    @Test fun `a task that was ticked or given another time loses its old alarm`() {
        val gone = ReminderPlan.plan(listOf(walk(now + 500)), emptyList(), now, again = false)
        assertEquals(listOf(walk(now + 500)), gone.cancel)
        assertTrue(gone.save.isEmpty() && gone.changed)
        val moved = ReminderPlan.plan(listOf(walk(now + 500)), listOf(walk(now + 900)), now, again = false)
        assertEquals(listOf(walk(now + 500)), moved.cancel)
        assertEquals(listOf(walk(now + 900)), moved.schedule)
    }

    @Test fun `a reminder whose time has just come keeps its alarm until it rings`() {
        // Rust lists times still ahead, so it is gone from the list; the alarm may be late.
        val due = walk(now - 30_000)
        val p = ReminderPlan.plan(listOf(due), emptyList(), now, again = false)
        assertTrue(p.cancel.isEmpty())
        assertEquals(listOf(due), p.save)
        assertFalse(p.changed)
        // Two minutes on it is dropped like any other that is gone from the list.
        val late = ReminderPlan.plan(listOf(due), emptyList(), now + 120_000, again = false)
        assertEquals(listOf(due), late.cancel)
        assertTrue(late.save.isEmpty())
    }

    // ── A task that repeats ──────────────────────────────────────────────────────

    @Test fun `the ring after this one comes from the rings Rust told of`() {
        val b = blog(now)
        assertEquals(Entry(5, now + week, "Write the blog post", listOf(now + 2 * week, now + 3 * week, now + 4 * week)), ReminderPlan.following(b, now))
        // A phone that was off for two weeks sets the coming ring, one, not the ones gone by.
        assertEquals(Entry(5, now + 3 * week, "Write the blog post", listOf(now + 4 * week)), ReminderPlan.following(b, now + 2 * week + 10))
        // The rings it was told of have run out: nothing to set until the core runs again.
        assertNull(ReminderPlan.following(b, now + 4 * week))
        assertNull(ReminderPlan.following(walk(now), now))
    }

    @Test fun `ring by ring a weekly task goes on without the core`() {
        var e: Entry? = blog(now, rings = 3)
        val rang = mutableListOf<Long>()
        while (e != null) { rang.add(e.atMs); e = ReminderPlan.following(e, e.atMs) }
        assertEquals(listOf(now, now + week, now + 2 * week, now + 3 * week), rang)
    }

    @Test fun `a repeat that has just come due is left to ring when Rust lists its next ring`() {
        // At the ring, Rust's list already shows next week. The alarm for this week is not
        // cancelled, and next week's is not set over it (one alarm per task): onFired sets it.
        val due = blog(now - 30_000)
        val next = blog(now - 30_000 + week)
        val p = ReminderPlan.plan(listOf(due), listOf(next), now, again = false)
        assertTrue(p.cancel.isEmpty() && p.schedule.isEmpty())
        assertEquals(listOf(due), p.save)
        assertFalse(p.changed)
        // The same on the first hand-over of a run.
        assertTrue(ReminderPlan.plan(listOf(due), listOf(next), now, again = true).schedule.isEmpty())
    }

    @Test fun `after it rang, what onFired set is what Rust lists`() {
        val rang = blog(now - 30_000)
        val set = ReminderPlan.following(rang, now)!!
        val listed = blog(now - 30_000 + week)
        // Rust knows of one ring more than the phone kept: the list is saved, no alarm is touched.
        val p = ReminderPlan.plan(listOf(set), listOf(listed), now, again = false)
        assertTrue(p.cancel.isEmpty() && p.schedule.isEmpty())
        assertEquals(listOf(listed), p.save)
        assertTrue(p.changed)
        assertFalse(ReminderPlan.plan(listOf(listed), listOf(listed), now + 60_000, again = false).changed)
    }

    @Test fun `a repeat given another time, or ticked early, moves its alarm`() {
        val friday = blog(now + 500)
        // "Every Friday at ten" in place of nine.
        val atTen = Entry(5, now + 800, "Write the blog post", listOf(now + 800 + week))
        val p = ReminderPlan.plan(listOf(friday), listOf(atTen), now, again = false)
        assertEquals(listOf(friday), p.cancel)
        assertEquals(listOf(atTen), p.schedule)
        // Ticked on Thursday: this week's ring is not wanted, next week's is.
        val ticked = ReminderPlan.plan(listOf(friday), listOf(blog(now + 500 + week)), now, again = false)
        assertEquals(listOf(friday), ticked.cancel)
        assertEquals(listOf(blog(now + 500 + week)), ticked.schedule)
        // A time changed in the two minutes after the ring came due: the old alarm goes too.
        val late = ReminderPlan.plan(listOf(blog(now - 30_000)), listOf(atTen), now, again = false)
        assertEquals(listOf(blog(now - 30_000)), late.cancel)
        assertEquals(listOf(atTen), late.schedule)
    }

    @Test fun `a repeat taken off the list or stopped loses its alarm`() {
        val p = ReminderPlan.plan(listOf(blog(now + 500)), emptyList(), now, again = false)
        assertEquals(listOf(blog(now + 500)), p.cancel)
        assertTrue(p.save.isEmpty())
    }

    @Test fun `a ring stopped on another device is not set again, and a repeat moves to its next`() {
        val listed = listOf(walk(now + 500), blog(now + 500), Entry(9, now + 700, "Stretch"), walk(now - 5))
        val stopped = listOf(walk(now + 500), blog(now + 500, rings = 2))
        val want = ReminderPlan.wanted(listed, stopped, now)
        assertEquals(listOf(Entry(5, now + 500 + week, "Write the blog post", listOf(now + 500 + 2 * week, now + 500 + 3 * week, now + 500 + 4 * week)), Entry(9, now + 700, "Stretch")), want)
        // What reminderStoppedElsewhere kept for the repeat is what the list now asks for.
        val kept = ReminderPlan.following(blog(now + 500), now)!!
        val p = ReminderPlan.plan(listOf(kept, Entry(9, now + 700, "Stretch")), want, now, again = false)
        assertTrue(p.cancel.isEmpty() && p.schedule.isEmpty())
        assertFalse(p.changed)
    }

    @Test fun `after a restart a repeat that went by is set for its next ring`() {
        val saved = listOf(walk(now - 10), walk(now + 500), blog(now - 10), blog(now + 300))
        assertEquals(
            listOf(walk(now + 500), Entry(5, now - 10 + week, "Write the blog post", listOf(now - 10 + 2 * week, now - 10 + 3 * week, now - 10 + 4 * week)), blog(now + 300)),
            ReminderPlan.afterRestart(saved, now))
    }

    @Test
    fun a_reminder_says_its_own_line_and_keeps_it_and_its_notes_through_the_rings() {
        val now = 1_800_000_000_000L
        val pills = Entry(9, now, "Take the pills", listOf(now + week), say = " Time for your evening pills ", note = "Two of the white ones")
        assertEquals("Time for your evening pills", ReminderPlan.spoken(pills))
        assertEquals("Reminder: Take the pills.", ReminderPlan.shown(pills))
        assertEquals("Reminder: Walk.", ReminderPlan.spoken(walk(now)))
        // The ring after this one says and shows the same.
        val next = ReminderPlan.following(pills, now)!!
        assertEquals(now + week, next.atMs)
        assertEquals(pills.say, next.say)
        assertEquals(pills.note, next.note)
        // A line or a note changed by hand is a change to keep, at the same time of ring.
        val held = listOf(pills.copy(atMs = now + 60_000))
        val reworded = listOf(pills.copy(atMs = now + 60_000, say = "Pills"))
        assertTrue(ReminderPlan.plan(held, reworded, now, false).changed)
        assertEquals(reworded, ReminderPlan.plan(held, reworded, now, false).save)
    }
}
