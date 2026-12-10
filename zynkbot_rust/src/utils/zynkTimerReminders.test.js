// To-do reminders on the desktop (zynkTimer.js, 2026-12-07): the list Rust hands over
// becomes timeouts, the task that rang stays until dismissed, and a changed list replaces
// the old one.
beforeEach(() => { jest.useFakeTimers(); jest.resetModules(); localStorage.clear(); global.Audio = function Audio() { return { play: () => Promise.resolve(), pause: () => {}, currentTime: 0 }; }; });
afterEach(() => { jest.useRealTimers(); });

test('a reminder rings at its time with the task named, and stays until dismissed', () => {
  const t = require('./zynkTimer');
  const said = [];
  t.setOnDone((line) => said.push(line));
  const now = Math.floor(Date.now() / 1000);
  t.setReminders([{ id: 7, name: 'Walk', at: now + 600 }, { id: 8, name: 'Far off', at: now + 30 * 3600 }, { id: 9, name: 'Gone by', at: now - 60 }]);
  jest.advanceTimersByTime(599 * 1000);
  expect(t.getState().reminder).toBeNull();
  jest.advanceTimersByTime(2 * 1000);
  expect(t.getState().ringing).toBe(true);
  expect(t.getState().reminder).toEqual({ id: 7, name: 'Walk', at: now + 600 });
  expect(said).toEqual(['Reminder: Walk.']);
  // The ring stops by itself after its 30 seconds; the line stays.
  jest.advanceTimersByTime(31 * 1000);
  expect(t.getState().ringing).toBe(false);
  expect(t.getState().reminder.name).toBe('Walk');
  t.dismissReminder();
  expect(t.getState().reminder).toBeNull();
});

// KI-151: stopped by hand on one device, the ring stops on the others.
test('a ring stopped on another device stops here, and the line stays to be read', () => {
  const t = require('./zynkTimer');
  const now = Math.floor(Date.now() / 1000);
  t.setReminders([{ id: 7, name: 'Walk', at: now + 60 }]);
  jest.advanceTimersByTime(61 * 1000);
  expect(t.ringingReminder()).toEqual({ id: 7, name: 'Walk', at: now + 60 });
  expect(t.reminderStoppedElsewhere(now + 999)).toBe(false);
  expect(t.getState().ringing).toBe(true);
  expect(t.reminderStoppedElsewhere(now + 60)).toBe(true);
  expect(t.getState().ringing).toBe(false);
  expect(t.ringingReminder()).toBeNull();
  expect(t.getState().reminder.name).toBe('Walk');
});

test('stopped elsewhere a moment before this clock reaches it: no ring here, and the line is shown', () => {
  const t = require('./zynkTimer');
  const now = Math.floor(Date.now() / 1000);
  t.setReminders([{ id: 7, name: 'Walk', at: now + 5 }, { id: 8, name: 'Later', at: now + 3600 }]);
  expect(t.reminderStoppedElsewhere(now + 3600)).toBe(false);   // an hour off is not this ring
  expect(t.reminderStoppedElsewhere(now + 5)).toBe(true);
  expect(t.getState().reminder.name).toBe('Walk');
  // The list handed over again a moment later does not bring it back.
  t.setReminders([{ id: 7, name: 'Walk', at: now + 5 }, { id: 8, name: 'Later', at: now + 3600 }]);
  jest.advanceTimersByTime(30 * 1000);
  expect(t.getState().ringing).toBe(false);
});

test('a timer ringing is not a reminder: nothing to tell the other devices', () => {
  const t = require('./zynkTimer');
  t.setTimer(10);
  jest.advanceTimersByTime(11 * 1000);
  expect(t.getState().ringing).toBe(true);
  expect(t.ringingReminder()).toBeNull();
});

test('a task ticked before its time does not ring: the next list no longer has it', () => {
  const t = require('./zynkTimer');
  const now = Math.floor(Date.now() / 1000);
  t.setReminders([{ id: 7, name: 'Walk', at: now + 600 }]);
  t.setReminders([]);
  jest.advanceTimersByTime(700 * 1000);
  expect(t.getState().ringing).toBe(false);
  expect(t.getState().reminder).toBeNull();
});

test('a time is written with its day', () => {
  const { dueWords } = require('./zynkTimer');
  const at = (y, m, d, h, mi) => Math.floor(new Date(y, m - 1, d, h, mi).getTime() / 1000);
  const now = new Date(2026, 11, 7, 9, 30).getTime();
  expect(dueWords(at(2026, 12, 7, 13, 0), now)).toMatch(/today$/);
  expect(dueWords(at(2026, 12, 8, 9, 5), now)).toMatch(/tomorrow$/);
  expect(dueWords(at(2026, 12, 6, 14, 0), now)).toMatch(/yesterday$/);
  expect(dueWords(at(2026, 12, 11, 12, 0), now)).toMatch(/Friday$/);
  expect(dueWords(at(2027, 1, 3, 14, 0), now)).toMatch(/January 3$/);
});

// The reminder form (2026-12-10): a line of the person's own is what is said, and the
// notes stay with the task that rang.
test('a reminder with its own line says that line, and carries its notes', () => {
  const t = require('./zynkTimer');
  const said = [];
  t.setOnDone((line) => said.push(line));
  const now = Math.floor(Date.now() / 1000);
  t.setReminders([{ id: 3, name: 'Take the pills', at: now + 60, say: ' Time for your evening pills ', note: 'Two of the white ones' }]);
  jest.advanceTimersByTime(61 * 1000);
  expect(said).toEqual(['Time for your evening pills']);
  expect(t.getState().reminder).toEqual({ id: 3, name: 'Take the pills', at: now + 60, note: 'Two of the white ones' });
});
