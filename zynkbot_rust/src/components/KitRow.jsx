import React, { useState } from 'react';
import Icon, { KitIcon } from './Icon';

/**
 * The kits button (2026-12-07): a small button first in the message box's own row, before
 * KB, in the same style, the puzzle piece alone (Matt: "Kits really isn't what it all is"). Tap it and one button per kit or snap-in that is on rises above
 * the box in a small sheet; pick one and the sheet goes away. A kit with one ready-made
 * message runs it on a tap (Grocery opens its list); a kit with several shows them in the
 * sheet, with a way back. The puzzle piece is the kit symbol.
 *
 * Until 2026-12-07 this was a row of its own above the message box, folding into a
 * puzzle-piece tab (Matt, 2026-12-06: "it's kind of clutter on the screen"; 2026-12-07: "a
 * bar right across the center of the screen, right above the conversation ... adding it as
 * the first icon in the row in the conversation text type window where you type before the
 * knowledge base ... a little less bulky and obvious").
 *
 * Props: kitsOn; kitOpen (the id of the kit whose messages are showing) with setKitOpen;
 * onPrompt(kit, prompt) when a ready-made message or window is chosen; disabled while a
 * reply is being written; big for the phone, where the opener is a full button of the grid
 * beside Send (Matt, 2026-12-11) and fills the cell it is put in. Since 2026-12-12 the button
 * says "Kits & snap-ins" on the phone and the desktop (Matt: "since we have the space now";
 * later that day: "use the and symbol ... the cube and then next to it kits over snap-ins"):
 * on the phone the symbol, then "Kits &" over "snap-ins"; on the desktop one line after it.
 *
 * off (Matt, 2026-12-21: "when in HIPAA mode ... disable all kits and snap-ins"): the button
 * stays where it is, grayed, and opens nothing; a tap calls onOff, which says why.
 */
/** The colour of each kit's edge in the phone's column; any other kit gets the slate one. */
const KIT_EDGE = { todo: '#8be9fd', grocery: '#50fa7b', kitchen: '#ffb86c', diet: '#ff79c6', scanner: '#bd93f9' };

export default function KitRow({ kitsOn, kitOpen, setKitOpen, onPrompt, disabled = false, big = false, off = false, onOff }) {
  const [open, setOpen] = useState(false);
  if (!kitsOn || kitsOn.length === 0) return null;
  const close = () => { setOpen(false); setKitOpen(null); };
  const choose = (kit, prompt) => { onPrompt(kit, prompt); close(); };
  const openKit = open ? kitsOn.find((k) => k.id === kitOpen) : null;
  const pill = { flexShrink: 0, display: 'inline-flex', alignItems: 'center', gap: '6px', padding: '6px 12px', borderRadius: '14px', background: '#1e1f29', border: '1px solid #44475a', color: '#f8f8f2', fontSize: '0.85rem', cursor: 'pointer', whiteSpace: 'nowrap' };
  const tab = { ...pill, padding: '6px 10px', color: '#9aa5c4' };
  // On a phone the sheet is a column, one full row per kit, each with an edge in the
  // kit's own colour (Matt, 2026-12-11: side by side it was "too many lines in parallel").
  const row = (kit) => (big
    ? { ...pill, width: '100%', boxSizing: 'border-box', justifyContent: 'flex-start', gap: '10px', padding: '12px 14px', borderRadius: '10px',
        fontSize: '0.95rem', borderLeft: `4px solid ${KIT_EDGE[kit?.id] || '#6272a4'}` }
    : pill);
  if (off) {
    return (
      <button type="button" onClick={() => onOff?.()} aria-disabled="true"
        title="Kits and snap-ins are off in HIPAA mode" aria-label="Kits and snap-ins are off in HIPAA mode"
        style={big
          ? { width: '100%', height: '100%', padding: '0', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: '6px', whiteSpace: 'normal',
              background: '#44475a', color: '#6272a4', border: 'none', borderRadius: '8px', cursor: 'not-allowed', opacity: 0.5, fontWeight: 'bold', fontSize: '0.75rem' }
          : { height: '28px', padding: '0 10px', display: 'inline-flex', alignItems: 'center', gap: '5px', whiteSpace: 'nowrap',
              background: '#44475a', color: '#6272a4', border: 'none', borderRadius: '6px', cursor: 'not-allowed', opacity: 0.5, fontWeight: 'bold', fontSize: '0.7rem' }}>
        {big
          ? <><Icon name="kits" /><span style={{ lineHeight: 1.15, textAlign: 'left' }}>Kits &amp;<br />snap-ins</span></>
          : <><Icon name="kits" /> Kits &amp; snap-ins</>}
      </button>
    );
  }
  return (
    <>
      <button type="button" onClick={() => (open ? close() : setOpen(true))} disabled={disabled} aria-expanded={open}
        title={open ? 'Hide your kits and snap-ins' : 'Your kits and snap-ins'} aria-label={open ? 'Hide your kits and snap-ins' : 'Your kits and snap-ins'}
        style={big
          ? { width: '100%', height: '100%', padding: '0', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: '6px', whiteSpace: 'normal',
              background: open ? 'linear-gradient(135deg, #8be9fd 0%, #50fa7b 100%)' : 'linear-gradient(135deg, #ffb86c 0%, #f0a050 100%)',
              color: '#282a36', border: 'none', borderRadius: '8px', cursor: disabled ? 'not-allowed' : 'pointer', opacity: disabled ? 0.5 : 1,
              fontWeight: 'bold', fontSize: '0.75rem', transition: 'all 0.2s', boxShadow: '0 2px 4px rgba(0,0,0,0.2)' }
          : { height: '28px', padding: '0 10px', display: 'inline-flex', alignItems: 'center', gap: '5px', whiteSpace: 'nowrap', background: open ? 'linear-gradient(135deg, #8be9fd 0%, #50fa7b 100%)' : 'linear-gradient(135deg, #6272a4 0%, #44475a 100%)',
              color: open ? '#282a36' : '#f8f8f2', border: 'none', borderRadius: '6px', cursor: disabled ? 'not-allowed' : 'pointer', fontWeight: 'bold', fontSize: '0.7rem', transition: 'all 0.2s' }}>
        {big
          ? <><Icon name="kits" /><span style={{ lineHeight: 1.15, textAlign: 'left' }}>Kits &amp;<br />snap-ins</span></>
          : <><Icon name="kits" /> Kits &amp; snap-ins</>}
      </button>
      {open && (
        <>
          {/* A tap anywhere else closes the sheet. */}
          <div onClick={close} style={{ position: 'fixed', inset: 0, zIndex: 20 }} aria-hidden="true" />
          <div role="group" aria-label="Your kits and snap-ins"
            style={{ position: 'absolute', bottom: 'calc(100% + 10px)', ...(big ? { right: 0, flexDirection: 'column', alignItems: 'stretch', minWidth: '100%' } : { left: 0, flexWrap: 'wrap', alignItems: 'center' }), zIndex: 21, display: 'flex', gap: '8px',
              width: 'max-content', maxWidth: 'calc(100vw - 40px)', boxSizing: 'border-box', padding: '10px', background: '#282a36', border: '1px solid #6272a4', borderRadius: '10px', boxShadow: '0 6px 20px rgba(0,0,0,0.45)' }}>
            {openKit ? (
              <>
                <button type="button" onClick={() => setKitOpen(null)} title="Back to the kits" aria-label="Back to the kits" style={tab}>
                  ‹ <KitIcon kit={openKit} />
                </button>
                {(openKit.prompts || []).map((pr) => (
                  <button key={`${openKit.id}-${pr.label}`} type="button" onClick={() => choose(openKit, pr)} title={`${openKit.name} kit`} style={row(openKit)}>
                    {pr.action ? <KitIcon kit={openKit} /> : null} {pr.label}
                  </button>
                ))}
              </>
            ) : (
              <>
                {kitsOn.map((kit) => {
                  const only = (kit.prompts || []).length === 1 ? kit.prompts[0] : null;
                  return (
                    <button key={kit.id} type="button" onClick={() => (only ? choose(kit, only) : setKitOpen(kit.id))}
                      title={only ? `${kit.name} kit: ${only.label}` : `${kit.name} kit: show its messages`} style={row(kit)}>
                      <KitIcon kit={kit} /> {kit.name}
                    </button>
                  );
                })}
              </>
            )}
          </div>
        </>
      )}
    </>
  );
}
