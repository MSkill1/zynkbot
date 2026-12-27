/**
 * The time a database row carries, in milliseconds, or NaN when it holds none.
 *
 * A row's created_at and updated_at come in two forms, both UTC. SQLite's own, from
 * datetime('now'), is "2026-12-05 10:00:00" with no zone: that is what a change made on
 * this device leaves (kits.rs, write_tags). A row that arrived from another device was
 * written from a chrono time (sync_outbox.rs) and reads "2026-12-05T10:00:00+00:00".
 *
 * Until 2026-12-17 the Grocery and To-do windows added a "Z" to whatever they were given.
 * That made the second form unreadable, so an item taken off the list on the phone never
 * showed under "Taken off the list" on the person's other devices and could not be put
 * back there (tester Mike, beta 2, on Linux and on Windows).
 */
export function storedTime(s) {
  let t = String(s || '').trim().replace(' ', 'T');
  if (!t) return NaN;
  // More than three decimals of a second is more than every engine reads.
  t = t.replace(/(\.\d{3})\d+/, '$1');
  const at = t.indexOf('T');
  if (at < 0) return Date.parse(t); // a day alone is read as UTC already
  const zoned = /(Z|[+-]\d\d(:?\d\d)?)$/i.test(t.slice(at));
  return Date.parse(zoned ? t : t + 'Z');
}
