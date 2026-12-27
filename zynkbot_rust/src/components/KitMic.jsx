import React from 'react';
import VoiceButton from './VoiceButton';

/**
 * The mic beside the add box of a kit's window (Matt, 2026-12-09: "a dictation button in each
 * of the kits and snap-ins ... in the window where you add foods. So you can dictate
 * Applebee's fish and chips"). It is the app's own mic button: tap, talk, tap again. The
 * words go into the box, to be looked at and added, and the full stop dictation puts at the
 * end of a sentence is left off, since an item is not a sentence.
 */
export const asItem = (t) => String(t || '').trim().replace(/[.。!]+$/, '').trim();

/** `current` with the dictated words after it. */
export const withSaid = (current, t) => { const c = String(current || ''); return (c && !c.endsWith(' ') ? c + ' ' : c) + t; };

export default function KitMic({ onText }) {
  return (
    <VoiceButton onTranscript={(t) => { const s = asItem(t); if (s) onText(s); }}
      style={{ width: '44px', height: '42px', minWidth: '44px', minHeight: '42px', flexShrink: 0 }} />
  );
}
