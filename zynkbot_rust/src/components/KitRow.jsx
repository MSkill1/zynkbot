import React, { useState } from 'react';

/**
 * The row above the message box: one button per kit or snap-in that is on (2026-11-27/29).
 * A kit with one ready-made message runs it on a tap (Grocery opens its list); a kit with
 * several shows them in place, with a way back.
 *
 * The row folds into one small tab at its right end and slides out again (Matt, 2026-12-06:
 * "collapse the things that were running, like my kits ... it's kind of clutter on the
 * screen. That you should be able to close if you want to"). The tab is a puzzle piece, for
 * the things that snap in. Folded or open is remembered on this device; a new install
 * starts open, so the buttons are found.
 *
 * Props: kitsOn; kitOpen (the id of the kit whose messages are showing) with setKitOpen;
 * onPrompt(kit, prompt) when a ready-made message or window is chosen.
 */
const KEY = 'zynkbot_kits_row_shut';

export default function KitRow({ kitsOn, kitOpen, setKitOpen, onPrompt }) {
  const [shut, setShut] = useState(() => { try { return localStorage.getItem(KEY) === '1'; } catch (_) { return false; } });
  if (!kitsOn || kitsOn.length === 0) return null;
  const fold = (v) => { setShut(v); if (v) setKitOpen(null); try { localStorage.setItem(KEY, v ? '1' : '0'); } catch (_) { /* private mode */ } };
  const pill = { flexShrink: 0, display: 'inline-flex', alignItems: 'center', gap: '6px', padding: '5px 12px', borderRadius: '14px', background: '#1e1f29', border: '1px solid #44475a', color: '#f8f8f2', fontSize: '0.8rem', cursor: 'pointer', whiteSpace: 'nowrap' };
  const tab = { ...pill, padding: '5px 10px', color: '#9aa5c4' };
  const openKit = shut ? null : kitsOn.find((k) => k.id === kitOpen);
  return (
    <div style={{ display: 'flex', gap: '8px', alignItems: 'center', marginBottom: '6px', padding: '0 4px 2px' }}>
      <div style={{ display: 'flex', gap: '8px', overflowX: 'auto', flex: 1, minWidth: 0 }}>
        {openKit && (
          <>
            <button type="button" onClick={() => setKitOpen(null)} title="Back to the kits" aria-label="Back to the kits" style={tab}>
              ‹ {openKit.icon}
            </button>
            {(openKit.prompts || []).map((pr) => (
              <button key={`${openKit.id}-${pr.label}`} type="button" onClick={() => onPrompt(openKit, pr)} title={`${openKit.name} kit`} style={pill}>
                {pr.action ? openKit.icon : ''} {pr.label}
              </button>
            ))}
          </>
        )}
        {!openKit && !shut && (
          <span className="kit-row-slide" style={{ display: 'inline-flex', gap: '8px' }}>
            {kitsOn.map((kit) => {
              const only = (kit.prompts || []).length === 1 ? kit.prompts[0] : null;
              return (
                <button key={kit.id} type="button" onClick={() => (only ? onPrompt(kit, only) : setKitOpen(kit.id))}
                  title={only ? `${kit.name} kit: ${only.label}` : `${kit.name} kit: show its messages`} style={pill}>
                  {kit.icon} {kit.name}
                </button>
              );
            })}
          </span>
        )}
      </div>
      {/* The tab stays at the right end, outside the part that scrolls, so it is never
          pushed off the screen by a long row or covered by the gear at the bottom left. */}
      {!openKit && (
        <button type="button" onClick={() => fold(!shut)} aria-expanded={!shut} style={tab}
          title={shut ? 'Show your kits and snap-ins' : 'Hide your kits and snap-ins'} aria-label={shut ? 'Show your kits and snap-ins' : 'Hide your kits and snap-ins'}>
          {shut ? '‹ 🧩' : '🧩 ›'}
        </button>
      )}
    </div>
  );
}
