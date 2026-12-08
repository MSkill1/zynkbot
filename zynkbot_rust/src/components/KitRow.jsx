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
 * reply is being written.
 */
export default function KitRow({ kitsOn, kitOpen, setKitOpen, onPrompt, disabled = false }) {
  const [open, setOpen] = useState(false);
  if (!kitsOn || kitsOn.length === 0) return null;
  const close = () => { setOpen(false); setKitOpen(null); };
  const choose = (kit, prompt) => { onPrompt(kit, prompt); close(); };
  const openKit = open ? kitsOn.find((k) => k.id === kitOpen) : null;
  const pill = { flexShrink: 0, display: 'inline-flex', alignItems: 'center', gap: '6px', padding: '6px 12px', borderRadius: '14px', background: '#1e1f29', border: '1px solid #44475a', color: '#f8f8f2', fontSize: '0.85rem', cursor: 'pointer', whiteSpace: 'nowrap' };
  const tab = { ...pill, padding: '6px 10px', color: '#9aa5c4' };
  return (
    <>
      <button type="button" onClick={() => (open ? close() : setOpen(true))} disabled={disabled} aria-expanded={open}
        title={open ? 'Hide your kits and snap-ins' : 'Your kits and snap-ins'} aria-label={open ? 'Hide your kits and snap-ins' : 'Your kits and snap-ins'}
        style={{ height: '28px', padding: '0 10px', background: open ? 'linear-gradient(135deg, #8be9fd 0%, #50fa7b 100%)' : 'linear-gradient(135deg, #6272a4 0%, #44475a 100%)',
          color: open ? '#282a36' : '#f8f8f2', border: 'none', borderRadius: '6px', cursor: disabled ? 'not-allowed' : 'pointer', fontWeight: 'bold', fontSize: '0.7rem', transition: 'all 0.2s' }}>
        <Icon name="kits" />
      </button>
      {open && (
        <>
          {/* A tap anywhere else closes the sheet. */}
          <div onClick={close} style={{ position: 'fixed', inset: 0, zIndex: 20 }} aria-hidden="true" />
          <div role="group" aria-label="Your kits and snap-ins"
            style={{ position: 'absolute', bottom: 'calc(100% + 10px)', left: 0, zIndex: 21, display: 'flex', flexWrap: 'wrap', gap: '8px', alignItems: 'center',
              width: 'max-content', maxWidth: 'calc(100vw - 40px)', padding: '10px', background: '#282a36', border: '1px solid #6272a4', borderRadius: '10px', boxShadow: '0 6px 20px rgba(0,0,0,0.45)' }}>
            {openKit ? (
              <>
                <button type="button" onClick={() => setKitOpen(null)} title="Back to the kits" aria-label="Back to the kits" style={tab}>
                  ‹ <KitIcon kit={openKit} />
                </button>
                {(openKit.prompts || []).map((pr) => (
                  <button key={`${openKit.id}-${pr.label}`} type="button" onClick={() => choose(openKit, pr)} title={`${openKit.name} kit`} style={pill}>
                    {pr.action ? <KitIcon kit={openKit} /> : null} {pr.label}
                  </button>
                ))}
              </>
            ) : kitsOn.map((kit) => {
              const only = (kit.prompts || []).length === 1 ? kit.prompts[0] : null;
              return (
                <button key={kit.id} type="button" onClick={() => (only ? choose(kit, only) : setKitOpen(kit.id))}
                  title={only ? `${kit.name} kit: ${only.label}` : `${kit.name} kit: show its messages`} style={pill}>
                  <KitIcon kit={kit} /> {kit.name}
                </button>
              );
            })}
          </div>
        </>
      )}
    </>
  );
}
