//! Stop, turn by turn (2026-12-18).
//!
//! Matt asked the phone's own model what to make for dinner, pressed Stop three seconds
//! later while the model was still loading, and asked again. The first question was not
//! stopped: the model read its whole prompt and wrote its whole reply, three minutes of
//! work, with the second question waiting behind it. The second reply came five minutes
//! after it was asked, when he had long gone on with a cloud model, and it was saved and
//! acted on all the same.
//!
//! Two causes. The device's model never looked at the stop flag; only the cloud streams
//! did. And that flag is one for the whole app, cleared when the next turn begins, so a
//! turn that had not started writing when the next one began could not have seen it.
//!
//! So turns are numbered as they begin, and Stop marks every turn begun so far. A later
//! turn has a higher number and is not touched by an earlier Stop; an earlier turn stays
//! stopped whatever begins after it. The page keeps the same count for its sends
//! (src/utils/sendTurns.js).

use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

pub struct Turns { begun: AtomicU64, stopped_through: AtomicU64 }

impl Turns {
    pub const fn new() -> Self { Turns { begun: AtomicU64::new(0), stopped_through: AtomicU64::new(0) } }
    /// A turn begins: its number, counted from 1.
    pub fn begin(&self) -> u64 { self.begun.fetch_add(1, SeqCst) + 1 }
    /// The person pressed Stop: every turn begun so far is stopped.
    pub fn stop_all(&self) { self.stopped_through.fetch_max(self.begun.load(SeqCst), SeqCst); }
    /// Was this turn stopped?
    pub fn stopped(&self, turn: u64) -> bool { turn <= self.stopped_through.load(SeqCst) }
}

/// The app's turns: begun in `commands::chat::generate_reply`, stopped by `cancel_generation`.
pub static TURNS: Turns = Turns::new();

/// What a turn answers with when it was stopped before anything was written. The page shows
/// no error for a send the person stopped; this is for the log and for other callers.
pub const STOPPED: &str = "stopped: the person pressed Stop";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_marks_the_turns_begun_so_far_and_not_the_one_that_begins_after_it() {
        let t = Turns::new();
        let first = t.begin();
        assert_eq!(first, 1);
        assert!(!t.stopped(first));
        t.stop_all();
        assert!(t.stopped(first));
        let second = t.begin();
        assert!(!t.stopped(second), "a turn begun after the Stop is not stopped by it");
        assert!(t.stopped(first), "and it does not take the Stop back from the earlier one");
    }

    #[test]
    fn stop_with_no_turn_begun_stops_nothing() {
        let t = Turns::new();
        t.stop_all();
        assert!(!t.stopped(t.begin()));
    }
}
