// Finding a word in a conversation (2026-12-09). Matt, far down a long thread, looking for
// a recipe given at its start: "I'd like to be able to search for chicken." The search box
// of Conversation History finds the threads (conversation_history::search: a LIKE on the
// title and on every message, the thread on screen included). These functions do the same
// matching on the page for the thread that is opened from a result: which messages hold
// the text, where it stands in each, and the stepping from the newest match towards the
// older ones, the way chat apps do it.
//
// The matching has to be the database's, or the list would say "found in 7" above a thread
// that marks 8: the typed text as one phrase, found anywhere, with upper and lower case
// taken as the same for the 26 plain letters only. That is all SQLite's LIKE folds ("É" and
// "é" stay different there), so it is all that is folded here.

/** Lower case for A to Z only, as SQLite's LIKE compares. The length never changes. */
export function foldAscii(s) {
  return String(s ?? '').replace(/[A-Z]/g, (c) => c.toLowerCase());
}

/** The typed text as it is searched for: trimmed, as the search command trims it. */
export function phraseOf(query) {
  return String(query ?? '').trim();
}

/** Where the phrase stands in the text: [[start, end], ...], left to right, never overlapping. */
export function findRanges(text, query) {
  const phrase = foldAscii(phraseOf(query));
  if (!phrase || typeof text !== 'string') return [];
  const hay = foldAscii(text);
  const out = [];
  let from = 0;
  for (;;) {
    const i = hay.indexOf(phrase, from);
    if (i < 0) break;
    out.push([i, i + phrase.length]);
    from = i + phrase.length;
  }
  return out;
}

/**
 * The text cut into pieces for drawing, [{ text, hit }], a hit being the phrase as the text
 * writes it. One piece that is no hit when the phrase is not there.
 */
export function markedPieces(text, query) {
  const whole = typeof text === 'string' ? text : '';
  const ranges = findRanges(whole, query);
  if (ranges.length === 0) return [{ text: whole, hit: false }];
  const out = [];
  let at = 0;
  for (const [a, b] of ranges) {
    if (a > at) out.push({ text: whole.slice(at, a), hit: false });
    out.push({ text: whole.slice(a, b), hit: true });
    at = b;
  }
  if (at < whole.length) out.push({ text: whole.slice(at), hit: false });
  return out;
}

/**
 * The ids of the messages that hold the phrase, in the thread's order (oldest first). A
 * message counts once however often it says the phrase, as in the list's count, and it is
 * the stored text that is searched, as the database searches it: a picture's one-line
 * record counts even while the page shows the picture in its place.
 */
export function matchingIds(messages, query) {
  const phrase = foldAscii(phraseOf(query));
  if (!phrase || !Array.isArray(messages)) return [];
  return messages
    .filter((m) => m && typeof m.content === 'string' && foldAscii(m.content).includes(phrase))
    .map((m) => m.id);
}

/** A place among `total` matches, kept inside 0..total-1. Places count from the newest match (0). */
export function clampPlace(place, total) {
  if (!(total > 0)) return 0;
  return Math.min(Math.max(0, Math.trunc(Number(place)) || 0), total - 1);
}

/** The id of the match at a place, counting from the newest; null when nothing matches. */
export function matchAt(ids, place) {
  if (!Array.isArray(ids) || ids.length === 0) return null;
  return ids[ids.length - 1 - clampPlace(place, ids.length)];
}

/** One step, 'older' or 'newer'. It stops at either end; the arrow there is greyed. */
export function stepPlace(place, total, direction) {
  return clampPlace(clampPlace(place, total) + (direction === 'older' ? 1 : -1), total);
}

/** "3 of 7": the newest match is 1. Empty when nothing matches. */
export function placeLabel(place, total) {
  return total > 0 ? `${clampPlace(place, total) + 1} of ${total}` : '';
}

/** What the list says beside a found thread: "found in 7", of its messages. Empty for a thread found by its title alone. */
export function foundInLabel(matchCount) {
  const n = Math.trunc(Number(matchCount)) || 0;
  return n > 0 ? `found in ${n}` : '';
}

/**
 * The list while a text is searched for: the conversation on screen first, under the heading
 * it has in the plain list, then the rest in the database's order (threads named for the
 * text, then by date). Without it on the list there is the one group, as before.
 */
export function resultGroups(sessions, currentSessionId) {
  const list = Array.isArray(sessions) ? sessions : [];
  const current = currentSessionId ? list.find((s) => s.session_id === currentSessionId) : null;
  if (!current) return { Results: list };
  const rest = list.filter((s) => s !== current);
  return rest.length > 0 ? { 'Current thread': [current], Results: rest } : { 'Current thread': [current] };
}

/**
 * How far the opened thread has to be scrolled to show a match: the marked word (or the
 * message, when the word is in a part the page does not draw) in the middle of what is
 * seen; something taller than that is shown from its top. All figures in pixels:
 * the box's and the target's top on the screen, their heights, and where the box is scrolled to now.
 */
export function scrollTopToShow({ boxTop, boxHeight, scrollTop, targetTop, targetHeight }) {
  const inContent = targetTop - boxTop + scrollTop;
  const room = boxHeight - targetHeight;
  return Math.max(0, Math.round(inContent - (room > 24 ? room / 2 : 12)));
}
