import { storedTime } from './storedTime';

test('both forms a row can carry give the same moment', () => {
  const want = Date.UTC(2026, 11, 5, 10, 0, 0);
  expect(storedTime('2026-12-05 10:00:00')).toBe(want); // written on this device
  expect(storedTime('2026-12-05T10:00:00+00:00')).toBe(want); // arrived from another device
  expect(storedTime('2026-12-05T10:00:00Z')).toBe(want);
  expect(storedTime('2026-12-05T05:00:00-05:00')).toBe(want);
  expect(storedTime(' 2026-12-05 10:00:00 ')).toBe(want);
});

test('parts of a second are kept, however many decimals the row holds', () => {
  const want = Date.UTC(2026, 11, 5, 10, 0, 0);
  expect(storedTime('2026-12-05 10:00:00.5')).toBe(want + 500);
  expect(storedTime('2026-12-05T10:00:00.123456789+00:00')).toBe(want + 123);
});

test('a day alone is the start of that day', () => {
  expect(storedTime('2026-12-05')).toBe(Date.UTC(2026, 11, 5));
});

test('nothing, or words that are not a time, give NaN, which is later than nothing', () => {
  for (const s of ['', null, undefined, 'yesterday']) expect(storedTime(s)).toBeNaN();
  expect(storedTime('') > 0).toBe(false);
});
