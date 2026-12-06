/**
 * The product's name, spelled right where text enters the page (Matt, 2026-12-06: people
 * copy out of the app, and he dictates into Zynkbot to have text corrected before it goes
 * anywhere else). Speech-to-text writes Zincbot, Zinkbot, Zyncbot, ZingBot, Sinkbot,
 * "Zinc bot"; people type ZynkBot or "Zynk bot". Every such form becomes "Zynkbot", and
 * "ZynkSync", "ZynkLink" and "Hey Zynk" likewise.
 *
 * Left alone: the right spelling, the all-lowercase one-word forms (addresses and file
 * names), and the word "zinc" by itself. `dictated` is for words from a speech recognizer,
 * which also writes "sync bot" for the name; typed, those two words are left alone unless
 * written as a name (SyncBot, Sync Bot).
 *
 * The same rule as fix_name in src-tauri/src/lib.rs, tested on the same sentences.
 */
const BOT = /\b(?:zynk|zinc|zink|zync|zing|sink)[ -]?bot(s|['’]s)?\b/gi;
const SYNC_NAMED = /\b(?:[Ss]ync[Bb]ot|Sync Bot)(s|['’]s)?\b/g;
const SYNC_SPOKEN = /\bsync[ -]?bot(s|['’]s)?\b/gi;
const PART = /\b(?:zynk|zinc|zink|zync)[ -]?(sync|link)\b/gi;
const HEY = /\b(hey,? )(?:zinc|zink|zync)\b/gi;

export function fixName(text, dictated = false) {
  if (!text) return text;
  let out = text.replace(BOT, (whole, suffix = '') => {
    const stem = whole.slice(0, whole.length - suffix.length);
    return stem === 'zynkbot' || stem === 'Zynkbot' ? whole : `Zynkbot${suffix}`;
  });
  out = out.replace(dictated ? SYNC_SPOKEN : SYNC_NAMED, (_, suffix = '') => `Zynkbot${suffix}`);
  out = out.replace(PART, (whole, part) => {
    if (whole === 'zynksync' || whole === 'zynklink') return whole;
    return part.toLowerCase() === 'sync' ? 'ZynkSync' : 'ZynkLink';
  });
  return out.replace(HEY, (_, hey) => `${hey}Zynk`);
}
