import { ruleTag, readRule, startOf, weekdayOf } from './ReminderForm';

jest.mock('@tauri-apps/api/core', () => ({ invoke: jest.fn() }));
jest.mock('./KitMic', () => ({ __esModule: true, default: () => null, withSaid: (a, b) => `${a} ${b}`.trim() }));

test('the choices of the form come to the rules the app keeps', () => {
  const base = { days: [], date: '2031-03-05', time: '09:00' };
  expect(ruleTag({ ...base, repeat: 'none' })).toBeNull();
  expect(ruleTag({ ...base, repeat: 'daily' })).toBe('daily@09:00');
  // Days in the week's order, whatever order they were tapped in; all seven is every day.
  expect(ruleTag({ ...base, repeat: 'weekly', days: ['thu', 'mon'] })).toBe('mon+thu@09:00');
  expect(ruleTag({ ...base, repeat: 'weekly', days: ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'] })).toBe('daily@09:00');
  expect(ruleTag({ ...base, repeat: 'weekly' })).toBeNull();
  expect(ruleTag({ ...base, repeat: 'other', days: ['fri'] })).toBe('other0:fri@09:00');
  expect(ruleTag({ ...base, repeat: 'monthly' })).toBe('monthly-5@09:00');
  expect(ruleTag({ ...base, repeat: 'yearly' })).toBe('yearly-03-05@09:00');
  expect(ruleTag({ ...base, repeat: 'daily', time: '' })).toBeNull();
  expect(weekdayOf('2031-03-05')).toBe('wed');
});

test('a kept rule is shown again as the choices that made it', () => {
  expect(readRule('daily@09:00')).toEqual({ repeat: 'daily', days: [], time: '09:00' });
  expect(readRule('mon+thu@18:30')).toEqual({ repeat: 'weekly', days: ['mon', 'thu'], time: '18:30' });
  expect(readRule('other1:fri@09:00')).toEqual({ repeat: 'other', days: ['fri'], time: '09:00' });
  expect(readRule('monthly-31@16:00')).toEqual({ repeat: 'monthly', days: [], time: '16:00' });
  expect(readRule('yearly-03-03@09:00')).toEqual({ repeat: 'yearly', days: [], time: '09:00' });
  expect(readRule(null)).toEqual({ repeat: 'none', days: [], time: '' });
});

test('a new reminder starts at the next whole hour; a plain task opens with no time', () => {
  const now = new Date(2031, 2, 5, 23, 20);
  expect(startOf(null, now)).toMatchObject({ name: '', date: '2031-03-06', time: '00:00', repeat: 'none' });
  expect(startOf({ id: 1, name: 'Call Ana' }, now)).toMatchObject({ name: 'Call Ana', date: '', time: '', repeat: 'none' });
  const due = Math.floor(new Date(2031, 2, 7, 9, 0).getTime() / 1000);
  expect(startOf({ id: 2, name: 'Blog', due, repeat_rule: 'fri@09:00', say: 'Blog day' }, now)).toMatchObject({ date: '2031-03-07', time: '09:00', repeat: 'weekly', days: ['fri'], say: 'Blog day' });
});
