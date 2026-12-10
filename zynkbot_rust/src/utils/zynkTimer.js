// Zynkbot's own timer and stopwatch on the desktop (2026-10-25). The phone has
// ZynkTimer.kt (exact alarms, a ring service); here the app itself counts, so a timer
// only rings while the app is open. State is kept in localStorage so a reload keeps it.
// One timer and one stopwatch at a time, like the phone.
const KEY = 'zynkbot_timer_state';
const RING_SECONDS = 30;

let state = { timers: [], nextId: 1, swStart: 0, swElapsed: 0, ringing: false, reminder: null };
try { const raw = localStorage.getItem(KEY); if (raw) { const p = JSON.parse(raw); state = { ...state, timers: Array.isArray(p.timers) ? p.timers : [], nextId: p.nextId || 1, swStart: p.swStart || 0, swElapsed: p.swElapsed || 0 }; } } catch (_) {}
// A timer that ended while the app was closed is gone; nothing can ring for it now.
state.timers = state.timers.filter((t) => t.end > Date.now());

const listeners = new Set();
const endHandles = new Map();
let ringAudio = null;
let ringLoop = null;
let ringStop = null;
let onDone = null; // (line) => void, set by the voice hook so the line can be spoken

function save() {
  try { localStorage.setItem(KEY, JSON.stringify({ timers: state.timers, nextId: state.nextId, swStart: state.swStart, swElapsed: state.swElapsed })); } catch (_) {}
  listeners.forEach((fn) => { try { fn(getState()); } catch (_) {} });
}

export function durationWords(totalSeconds) {
  const h = Math.floor(totalSeconds / 3600);
  const m = Math.floor((totalSeconds % 3600) / 60);
  const s = totalSeconds % 60;
  const parts = [];
  if (h) parts.push(`${h} hour${h > 1 ? 's' : ''}`);
  if (m) parts.push(`${m} minute${m > 1 ? 's' : ''}`);
  if (s && !h) parts.push(`${s} second${s > 1 ? 's' : ''}`);
  if (!parts.length) parts.push('0 seconds');
  return parts.join(' and ');
}

function armAll() {
  endHandles.forEach((h) => clearTimeout(h));
  endHandles.clear();
  state.timers.forEach((t) => { endHandles.set(t.id, setTimeout(() => fire(t.id), Math.max(0, t.end - Date.now()))); });
}

function fire(id) {
  endHandles.delete(id);
  const t = state.timers.find((x) => x.id === id);
  state.timers = state.timers.filter((x) => x.id !== id);
  const line = `Your ${durationWords(t ? t.total : 0)} timer is done.`;
  startRing(line);
  save();
}

function startRing(line, reminder = null) {
  stopRing();
  ringFor = reminder;
  state.ringing = true;
  try {
    ringAudio = new Audio(`${process.env.PUBLIC_URL || ''}/wake_chime.wav`);
    const play = () => { try { ringAudio.currentTime = 0; ringAudio.play().catch(() => {}); } catch (_) {} };
    play();
    ringLoop = setInterval(play, 1500);
  } catch (_) {}
  ringStop = setTimeout(stopRing, RING_SECONDS * 1000);
  if (onDone) { try { onDone(line); } catch (_) {} }
}

// The reminder the ring is for; null for a timer's ring and when quiet.
let ringFor = null;
export function ringingReminder() { return ringFor; }

export function stopRing() {
  ringFor = null;
  if (ringLoop) { clearInterval(ringLoop); ringLoop = null; }
  if (ringStop) { clearTimeout(ringStop); ringStop = null; }
  if (ringAudio) { try { ringAudio.pause(); } catch (_) {} ringAudio = null; }
  if (state.ringing) { state.ringing = false; save(); }
}

export function setOnDone(fn) { onDone = fn; }

// Reminders: to-do tasks with a time (todo.rs, 2026-12-07). The list is Rust's (the
// `todo_due` command: [{ id, name, at }], `at` in seconds); it is handed over again after
// anything that may have changed it and once a minute, and the timeouts here are made to
// match. Like a timer, a reminder only rings while the app is open. The one that rang last
// stays in `state.reminder` until it is dismissed, so it can be read after the ring ends.
const reminderHandles = new Map();   // task id -> { h: the timeout, r: the task }
const stoppedElsewhere = new Set();  // moments stopped on another device before this clock reached them
const FAR = 6 * 3600 * 1000; // further off than this is armed by a later hand-over
export function setReminders(list) {
  reminderHandles.forEach(({ h }) => clearTimeout(h));
  reminderHandles.clear();
  (list || []).forEach((r) => {
    const wait = r.at * 1000 - Date.now();
    if (wait <= 0 || wait > FAR || stoppedElsewhere.has(r.at)) return;
    reminderHandles.set(r.id, { r, h: setTimeout(() => {
      reminderHandles.delete(r.id);
      // `say`: the person's own line for this reminder, when the form holds one; `note`: its
      // notes, shown with it (2026-12-10).
      state.reminder = { id: r.id, name: r.name, at: r.at, ...(r.note ? { note: r.note } : {}) };
      startRing(String(r.say || '').trim() || `Reminder: ${String(r.name).replace(/[. ]+$/, '')}.`, state.reminder);
      save();
    }, wait) });
  });
}
// Another device says the ring for the task at this moment was stopped there (KI-151, Matt,
// 2026-12-08: "I stopped it on one phone, but it kept going off on the other"). Ringing
// here: the ring stops and the notice stays to be read. Not yet rung here, this clock being
// a little behind: it will not ring, and the notice is shown.
export function reminderStoppedElsewhere(at) {
  if (ringFor && ringFor.at === at) { stopRing(); return true; }
  for (const [id, { h, r }] of reminderHandles) {
    if (r.at !== at || Math.abs(r.at * 1000 - Date.now()) > 120000) continue;
    clearTimeout(h); reminderHandles.delete(id); stoppedElsewhere.add(at);
    state.reminder = { id: r.id, name: r.name, at: r.at, ...(r.note ? { note: r.note } : {}) };
    save();
    return true;
  }
  return false;
}
export function dismissReminder() {
  state.reminder = null;
  stopRing();
  save();
}

/** "1:00 PM today", "9:05 AM tomorrow", "12:00 PM Friday", "2:00 PM January 3": a task's time as the list shows it. */
export function dueWords(at, now = Date.now()) {
  const d = new Date(at * 1000);
  const clock = d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  const midnight = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((midnight(d) - midnight(new Date(now))) / 86400000);
  const day = days === 0 ? 'today' : days === 1 ? 'tomorrow' : days === -1 ? 'yesterday'
    : days > 1 && days < 7 ? d.toLocaleDateString([], { weekday: 'long' }) : d.toLocaleDateString([], { month: 'long', day: 'numeric' });
  return `${clock} ${day}`;
}

export function joinWords(items) {
  if (items.length <= 1) return items[0] || '';
  if (items.length === 2) return `${items[0]} and ${items[1]}`;
  return `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`;
}
export function setTimer(seconds) {
  const t = { id: state.nextId++, end: Date.now() + seconds * 1000, total: seconds };
  state.timers = [...state.timers, t].sort((a, b) => a.end - b.end);
  armAll();
  save();
  return `Timer set for ${durationWords(seconds)}.`;
}
function removeTimer(id) {
  state.timers = state.timers.filter((x) => x.id !== id);
  armAll();
  stopRing();
  save();
}
export function cancelTimerById(id) { removeTimer(id); }
/** seconds = 0: the only timer, or ask which when there are several. */
export function cancelTimer(seconds = 0) {
  const list = state.timers;
  if (!list.length) return 'No timer is running.';
  if (seconds > 0) {
    const t = list.find((x) => x.total === seconds);
    if (!t) return `There is no ${durationWords(seconds)} timer.`;
    removeTimer(t.id);
    return `The ${durationWords(t.total)} timer is cancelled.`;
  }
  if (list.length === 1) { removeTimer(list[0].id); return 'Timer cancelled.'; }
  return `You have ${list.length} timers: ${joinWords(list.map((t) => durationWords(t.total)))}. Say cancel the ${durationWords(list[0].total)} timer.`;
}
export function secondsLeft(t) { return Math.max(0, Math.ceil((t.end - Date.now()) / 1000)); }
export function checkTimer() {
  const list = state.timers;
  if (!list.length) return 'No timer is running.';
  if (list.length === 1) return `${durationWords(secondsLeft(list[0]))} left.`;
  return list.map((t) => `${durationWords(t.total)} timer: ${durationWords(secondsLeft(t))} left.`).join(' ');
}
export function stopwatchElapsedMs() {
  return state.swStart ? state.swElapsed + (Date.now() - state.swStart) : state.swElapsed;
}
export function startStopwatch() {
  if (!state.swStart) state.swStart = Date.now();
  save();
  return 'Stopwatch started.';
}
export function stopStopwatch() {
  if (state.swStart) { state.swElapsed = stopwatchElapsedMs(); state.swStart = 0; }
  save();
  return `Stopwatch stopped at ${durationWords(Math.floor(state.swElapsed / 1000))}.`;
}
export function resetStopwatch() {
  state.swStart = 0; state.swElapsed = 0;
  save();
  return 'Stopwatch reset.';
}
export function checkStopwatch() {
  const secs = Math.floor(stopwatchElapsedMs() / 1000);
  if (!state.swStart && secs === 0) return 'The stopwatch is not running.';
  return durationWords(secs) + (state.swStart ? '.' : ', stopped.');
}
export function getState() {
  return { timers: state.timers.slice(), alarms: [], sw_running: !!state.swStart, sw_elapsed_ms: stopwatchElapsedMs(), ringing: state.ringing, reminder: state.reminder, exact_allowed: true };
}
export function subscribe(fn) { listeners.add(fn); return () => listeners.delete(fn); }

armAll();
