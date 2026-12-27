// Whether a typed turn shows the search and waits for a tap before it runs
// (Matt, 2026-12-11). The card is there so a wrong search can be corrected, and it
// stays the way a new install behaves. Someone who would rather not tap each time
// switches it off on the card itself or in the list of sources under an answer.
// Kept on this device only. A "Hey Zynk" turn never asks, whatever this says.
const KEY = 'zynkbot_search_ask_first';
const CHANGED = 'zynkbot-search-pref';

export function searchAsksFirst() {
  try { return localStorage.getItem(KEY) !== 'false'; } catch (_) { return true; }
}

export function setSearchAsksFirst(on) {
  try { localStorage.setItem(KEY, on ? 'true' : 'false'); } catch (_) { /* private mode */ }
  try { window.dispatchEvent(new Event(CHANGED)); } catch (_) { /* no window */ }
}

// Calls back when the choice changes anywhere in the app; returns the way to stop.
export function onSearchPrefChange(fn) {
  window.addEventListener(CHANGED, fn);
  return () => window.removeEventListener(CHANGED, fn);
}
