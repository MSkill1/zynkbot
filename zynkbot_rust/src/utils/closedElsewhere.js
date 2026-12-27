// New on one device closes the thread in the table on every device, but a device already
// showing that thread never looked and kept it on screen (KI-137, tester Mike, 2026-12-09).
// The page now asks the backend about the thread it is showing (is_thread_closed) when it
// comes back to the front, when a sync brings news and a few seconds after its own reply.
// This file is the rule for what to do with the answer.
//
// A change is what counts, never two clocks compared: a thread is cleared only when this
// device saw it open after its own last message and now finds it closed. So
//   - a closed thread opened from History to read stays: it was never seen open here;
//   - a thread this device has just written in stays, even when another device's clock runs
//     ahead and its close therefore looks newer than the message: this device has not seen
//     the thread open since it wrote;
//   - a device with a reply under way, a draft typed, a message being edited or a voice
//     turn going is left alone, and looks again the next time it asks.

export const CLOSED_ELSEWHERE_NOTICE = 'This conversation was closed on another device. It is in History.';

// What the answer means for the thread on screen:
//   'open'   it is open: remember that this device has seen it open
//   'clear'  it was seen open here and is closed now, and nobody is using this device
//   'leave'  anything else
export function closedElsewhere({ closed, seenOpen, count, isLoading, hasDraft, editing, voice }) {
  // While this device's own reply is under way the answer may be from before its message.
  if (!closed) return isLoading ? 'leave' : 'open';
  if (!seenOpen || !(count > 0)) return 'leave';
  if (isLoading || hasDraft || editing || voice) return 'leave';
  return 'clear';
}

// What one page remembers between questions. App.jsx keeps one of these for its lifetime.
export function makeClosedWatch() {
  let seenOpen = null; // the thread this device has seen open since it last wrote in it
  let writes = 0;      // this device's own sends: an answer asked before one and read after it is dropped
  return {
    // A reply is under way: this device is writing in the thread on screen.
    wrote() { seenOpen = null; writes += 1; },
    // The thread now on screen was put there because it is the latest open thread.
    adopted(sessionId) { seenOpen = sessionId; },
    // Another thread was put on screen by hand (History, a memory's conversation), or the
    // screen was emptied: nothing is known about what is there now.
    changed() { seenOpen = null; },
    // Taken before the backend is asked, handed back with its answer.
    mark() { return writes; },
    // The backend's answer about `sessionId`; `now` is the page as it is when the answer is read
    // ({ sessionId, count, isLoading, hasDraft, editing, voice }).
    answer(mark, sessionId, closed, now) {
      if (mark !== writes || !now || now.sessionId !== sessionId) return 'leave';
      const verdict = closedElsewhere({ ...now, closed, seenOpen: seenOpen === sessionId });
      if (verdict === 'open') seenOpen = sessionId;
      if (verdict === 'clear') seenOpen = null;
      return verdict;
    },
  };
}

// One question about the thread on screen, start to finish. `page()` gives the page as it is
// at that moment ({ userId, sessionId, count, isLoading, hasDraft, editing, voice }); `ask`
// puts the question to the backend (is_thread_closed); `clear` empties the screen and says
// why. Resolves to true when it cleared. An empty conversation is not asked about, and a
// question the backend could not answer changes nothing.
export async function askAboutShownThread(watch, page, ask, clear) {
  const st = page();
  if (!st || !st.userId || !(st.count > 0)) return false;
  const mark = watch.mark();
  let closed = false;
  try {
    closed = (await ask(st.sessionId, st.userId)) === true;
  } catch (e) {
    console.warn('[Session] could not ask whether this thread was closed:', e);
    return false;
  }
  if (watch.answer(mark, st.sessionId, closed, page()) !== 'clear') return false;
  clear();
  return true;
}
