// Translate (Matt, 2026-12-12): the language text is translated into, chosen once and kept
// on this device. The conversation's Translate mode and the Quick window's Translate share
// it. The language travels in the mode's name, after a colon (chat_modes.rs: translate_to).
const KEY = 'zynkbot_translate_to';
const CHANGED = 'zynkbot-translate-to';

export const LANGUAGES = [
  'Spanish', 'French', 'German', 'Italian', 'Portuguese', 'Dutch', 'Polish', 'Ukrainian', 'Russian',
  'Arabic', 'Hebrew', 'Turkish', 'Hindi', 'Chinese (Simplified)', 'Chinese (Traditional)', 'Japanese',
  'Korean', 'Vietnamese', 'Tagalog', 'English',
];

export function translateTo() {
  try { const v = localStorage.getItem(KEY); return LANGUAGES.includes(v) ? v : 'Spanish'; } catch (_) { return 'Spanish'; }
}

export function setTranslateTo(language) {
  if (!LANGUAGES.includes(language)) return;
  try { localStorage.setItem(KEY, language); } catch (_) { /* private mode */ }
  try { window.dispatchEvent(new Event(CHANGED)); } catch (_) { /* no window */ }
}

// Calls back when the language is changed anywhere in the app; returns the way to stop.
export function onTranslateToChange(fn) {
  window.addEventListener(CHANGED, fn);
  return () => window.removeEventListener(CHANGED, fn);
}

// The mode name sent with a message to be translated.
export function translateMode(language = translateTo()) {
  return `translate:${language}`;
}

// What the other direction is, for the line under the picker.
export function otherWay(language) {
  return language === 'English' ? null : `Text already in ${language} comes back in English.`;
}
