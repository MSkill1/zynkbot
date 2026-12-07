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
