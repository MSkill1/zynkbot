// What a dish's name says it was made from, among the things the kitchen holds (Matt,
// 2026-12-18: Plan my week built a dinner on a brisket he had already eaten, because the
// kitchen learns that something was used only when it is told). After a dish is made the
// Kitchen window asks about each such thing, once for each time the dish is made: "Did that
// use up your brisket?"
//
// By the words of the names, nothing cleverer: "Ground beef taco bowl" names "2lb 85/15
// ground beef", "Brisket" names "brisket". Every word of the thing has to be in the dish,
// so "chicken broth" is not asked about after "chicken thighs".

const SKIP = new Set(['the', 'and', 'with', 'for', 'from', 'a', 'an', 'of', 'in', 'on', 'my', 'our', 'frozen', 'fresh', 'leftover',
  'lb', 'lbs', 'oz', 'pound', 'pounds', 'ounce', 'ounces', 'pack', 'package', 'bag', 'can', 'jar', 'box', 'bottle', 'style']);
const stem = (w) => {
  let s = w;
  if (s.endsWith('ies') && s.length > 4) return `${s.slice(0, -3)}y`;
  if (s.endsWith('oes') && s.length > 4) return s.slice(0, -2);
  if (!s.endsWith('ss') && s.endsWith('s') && s.length > 3) s = s.slice(0, -1);
  return s;
};

/** The words a name is known by: no amounts ("2lb", "85/15"), no small words, plurals as one. */
export const nameWords = (name) => String(name || '').toLowerCase().replace(/\([^)]*\)/g, ' ')
  .split(/[^a-z0-9/']+/).filter((w) => w && !/\d/.test(w)).map((w) => w.replace(/'s$|'/g, ''))
  .filter((w) => w.length > 1 && !SKIP.has(w)).map(stem);

/** Of `things` ({ name, ... }), those the dish's name names: each with all of its words in the dish. */
export function usedBy(dish, things) {
  const said = new Set(nameWords(dish));
  if (said.size === 0) return [];
  return (things || []).filter((t) => { const w = nameWords(t.name); return w.length > 0 && w.every((x) => said.has(x)); });
}

// Asked once for each making: what was answered is kept on the device, by the dish's row,
// the day it was made and the thing's name. The day is part of it since 2026-12-18: a dish
// made again keeps its row, so without the day a dish was asked about once and never again.
const ASKED_KEY = 'zynkbot_kitchen_used_asked';
const read = () => { try { const v = JSON.parse(localStorage.getItem(ASKED_KEY) || '[]'); return Array.isArray(v) ? v : []; } catch (_) { return []; } };
const askedKey = (mealId, made, name) => `${mealId}@${made || ''}:${String(name || '').trim().toLowerCase()}`;
export const usedAsked = (mealId, made, name) => read().includes(askedKey(mealId, made, name));
export const markUsedAsked = (mealId, made, name) => {
  try { localStorage.setItem(ASKED_KEY, JSON.stringify([...read(), askedKey(mealId, made, name)].slice(-300))); } catch (_) { }
};

// Portions of a dish that went into the freezer, by "Froze it", by the meal prep question or
// by "I froze the rest of the chili": the freezer's entry of that name is the dish itself, and
// making the dish did not use it up. Seen in the phone-shaped view on 2026-12-18: six portions
// of beef chili went in, and the window then asked "Did that use up your Beef chili?". The
// app notes it with the dish, for that making (`frozen` in meals.rs), and the window does not
// ask about the freezer's entry that is the same dish.

/** The same dish by its words: "Beef chili" and "beef chilis". */
export const sameDish = (a, b) => {
  const x = nameWords(a); const y = new Set(nameWords(b));
  return x.length > 0 && new Set(x).size === y.size && x.every((w) => y.has(w));
};

/** A dish made today or yesterday is fresh enough to ask about; an old one without an answer is not. */
export const madeLately = (made, today) => {
  const a = new Date(`${made}T12:00:00`); const b = new Date(`${today}T12:00:00`);
  if (Number.isNaN(a.getTime()) || Number.isNaN(b.getTime())) return false;
  const days = Math.round((b - a) / 86400000);
  return days >= 0 && days <= 1;
};
