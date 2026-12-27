import React, { useState } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import ControlsPage from './ControlsPage';
import { KitVoiceButton } from './VoiceCommands';

/**
 * The Scanner kit's window (Matt, 2026-12-06: the barcode scanner as a kit of its own).
 * Point the phone at a package, see what it is and, for food, what one serving holds, and
 * put it on the Grocery list or in the Food log with one tap.
 *
 * - The scanner is the app's own (ScanActivity.kt through window.AndroidBarcode); on a
 *   computer there is no camera, so the number under the barcode is typed.
 * - A lookup is one request to Open Food Facts with the barcode number (scan_lookup). The
 *   kit's switch is the permission, and the page says what is sent.
 * - Open Food Facts is a food database: most things that are not food are not there. For
 *   those the person types the name once (scan_remember); the next scan of that barcode is
 *   answered from the device and nothing is sent.
 *
 * Props: userId; groceryOn and dietOn say which of the two places a scan can go; notify.
 */
const whole = (x) => Math.round(x).toLocaleString('en-US');
const one = (x) => String(Math.round(x * 10) / 10);

export default function ScanModal({ userId, groceryOn, kitchenOn, dietOn, notify, onClose }) {
  const canScan = typeof window !== 'undefined' && !!window.AndroidBarcode;
  const [typed, setTyped] = useState('');
  const [res, setRes] = useState(null);       // { busy, code } | the answer | { error, code }
  const [name, setName] = useState('');
  const [amount, setAmount] = useState('1');
  const [done, setDone] = useState('');       // what the last tap did, said on the page

  const lookUp = async (code) => {
    setDone(''); setRes({ busy: true, code });
    try {
      const a = await invoke('scan_lookup', { userId, code });
      setRes(a); setName(a.name || ''); setAmount('1');
    } catch (e) { setRes({ error: String(e), code }); }
  };
  const scan = async () => {
    const code = await new Promise((resolve) => { window.__scanResolve = resolve; try { window.AndroidBarcode.scan(); } catch (_) { resolve(null); } });
    if (code) lookUp(code);                    // null: cancelled, or the camera was refused
  };
  const lookUpTyped = () => {
    const d = typed.replace(/[\s-]/g, '');
    if (!/^\d{8,14}$/.test(d)) { notify?.('The number under a barcode has 8 to 14 digits.'); return; }
    setTyped(''); lookUp(d);
  };

  // A name the person typed, or changed, is kept for this barcode. One that came from the
  // lookup unchanged is not: the next scan asks again and shows the numbers again.
  const keepName = async () => {
    const n = name.trim();
    if (!n || (res.from === 'online' && n === res.name)) return;
    if (res.from === 'yours' && n === res.name) return;
    await invoke('scan_remember', { userId, code: res.code, name: n });
  };
  const toList = async () => {
    const n = name.trim();
    if (!n) { notify?.('Type what it is called first.'); return; }
    try {
      await keepName();
      await invoke('kit_add_item', { kitId: 'grocery', userId, name: n, section: null, quantity: null });
      setDone(`${n} is on your Grocery list.`); setRes(null);
    } catch (e) { notify?.(`Could not add it: ${e}`); }
  };
  // "I have it": into the kitchen, on the shelf where such a thing is kept (Matt, 2026-12-12).
  const toKitchen = async () => {
    const n = name.trim();
    if (!n) { notify?.('Type what it is called first.'); return; }
    try {
      await keepName();
      setDone(await invoke('scan_to_kitchen', { name: n })); setRes(null);
    } catch (e) { notify?.(`Could not add it: ${e}`); }
  };
  const remember = async () => {
    const n = name.trim();
    if (!n) { notify?.('Type what it is called first.'); return; }
    try { await keepName(); setDone(`Kept: the next scan of this barcode is ${n}.`); setRes(null); }
    catch (e) { notify?.(`Could not keep it: ${e}`); }
  };
  const toLog = async () => {
    try {
      const e = await invoke('diet_log_product', { userId, product: res.product, amount: amount.trim() || '1', meal: null, day: null });
      setDone(`Logged ${e.amount ? `${e.amount} ` : ''}${e.food}: ${whole(e.numbers.kcal)} kcal.`); setRes(null);
    } catch (e) { notify?.(`Could not log it: ${e}`); }
  };

  const small = { color: '#9aa5c4', fontSize: '0.8rem', lineHeight: 1.45 };
  const field = { background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '7px 8px', fontSize: '0.9rem', boxSizing: 'border-box' };
  const btn = { background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '6px', padding: '8px 12px', cursor: 'pointer', fontSize: '0.85rem', fontWeight: 600 };
  const plain = { ...btn, background: '#44475a', color: '#f8f8f2', fontWeight: 400 };
  const linkBtn = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.85rem', padding: 0 };
  const p = res && res.product;
  const serving = p ? (p.serving_g > 0 ? p.serving_g : 100) : 0;
  const per = (x) => x * serving / 100;

  return (
    <ControlsPage icon="📷" title="Scanner" subtitle="What is this package, and what is in it" accent="#8be9fd" onClose={onClose} closeLabel="Close" zIndex={1200}>
      <KitVoiceButton section="Scanner kit" />
      {canScan
        ? <button type="button" style={{ ...btn, width: '100%', padding: '14px', fontSize: '1rem' }} onClick={scan}><Icon name="camera" /> Scan a barcode</button>
        : <div style={small}>Scanning uses a phone's camera. On this device, type the number printed under the barcode.</div>}
      <div style={{ display: 'flex', gap: '8px', marginTop: '10px' }}>
        <input type="text" inputMode="numeric" aria-label="The number under a barcode" placeholder={canScan ? 'Or type the number under the barcode' : 'The number under the barcode'}
          value={typed} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') lookUpTyped(); }} style={{ ...field, flex: 1, minWidth: 0 }} />
        <button type="button" style={plain} onClick={lookUpTyped}>Look up</button>
      </div>

      {done && <div role="status" style={{ marginTop: '12px', padding: '8px 10px', borderRadius: '8px', background: '#21222c', borderLeft: '3px solid #50fa7b', fontSize: '0.9rem' }}>{done}</div>}

      {res && (
        <div style={{ background: '#21222c', borderRadius: '8px', padding: '12px', marginTop: '12px' }}>
          <div style={small}>Barcode {res.code}</div>
          {res.busy && <div style={{ marginTop: '4px' }}>Looking it up…</div>}
          {res.error && <div style={{ color: '#ffb86c', marginTop: '4px', fontSize: '0.9rem' }}>{res.error}</div>}
          {res.from === 'online' && (
            <>
              <div style={{ fontSize: '1.05rem', marginTop: '2px' }}>{res.name}{res.brand && !res.name.toLowerCase().includes(res.brand.toLowerCase()) ? ` · ${res.brand}` : ''}</div>
              {p
                ? <div style={{ ...small, marginTop: '4px' }}>One serving{p.serving ? `, ${p.serving}` : ' of 100 g'}: {whole(per(p.per100.kcal))} kcal, {one(per(p.per100.carbs))} g carbs, {one(per(p.per100.fiber))} g fiber, {one(per(p.per100.protein))} g protein, {one(per(p.per100.fat))} g fat. Volunteers type these in: compare with the label.</div>
                : <div style={{ ...small, marginTop: '4px' }}>Open Food Facts has its name and no nutrition numbers for it.</div>}
            </>
          )}
          {res.from === 'yours' && <div style={{ ...small, marginTop: '4px' }}>You named this one before. Nothing was looked up.</div>}
          {res.from === 'none' && (
            <div style={{ ...small, marginTop: '4px', color: '#f8f8f2' }}>
              Open Food Facts does not have this barcode. It is a food database, so most things that are not food are missing.
              If the number above matches the package, type what it is: Zynkbot keeps the name, and the next scan of it asks nobody.
            </div>
          )}
          {res.from && (
            <>
              <label style={{ ...small, display: 'block', marginTop: '10px' }}>What to call it
                <input type="text" aria-label="What to call it" value={name} onChange={(e) => setName(e.target.value)} style={{ ...field, width: '100%', marginTop: '3px' }} placeholder="dish soap" />
              </label>
              <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', marginTop: '10px' }}>
                {groceryOn && <button type="button" style={btn} onClick={toList}>Add to the Grocery list</button>}
                {kitchenOn && <button type="button" style={groceryOn ? plain : btn} onClick={toKitchen}>I have it: add to the Kitchen</button>}
                {!groceryOn && res.from !== 'online' && <button type="button" style={btn} onClick={remember}>Keep this name</button>}
                <button type="button" style={plain} onClick={() => setRes(null)}>Close</button>
              </div>
              {!groceryOn && <div style={{ ...small, marginTop: '8px' }}>With the Grocery kit on, a scan can go straight onto your list.</div>}
              {dietOn && p && (
                <div style={{ display: 'flex', gap: '10px', alignItems: 'flex-end', marginTop: '12px', borderTop: '1px solid #44475a', paddingTop: '10px' }}>
                  <label style={{ ...small, display: 'flex', flexDirection: 'column', gap: '2px' }}>Ate some? Servings, or a weight
                    <input type="text" aria-label="How much you ate" value={amount} onChange={(e) => setAmount(e.target.value)} style={{ ...field, width: '120px' }} placeholder="1, half, 6 oz" />
                  </label>
                  <button type="button" style={plain} onClick={toLog}>Add to the Food log</button>
                </div>
              )}
            </>
          )}
          {res.error && <div style={{ marginTop: '8px' }}><button type="button" style={linkBtn} onClick={() => setRes(null)}>Close</button></div>}
        </div>
      )}

      <div style={{ ...small, marginTop: '16px' }}>
        The camera's picture is read inside Zynkbot and is never saved or sent. A scan sends the barcode number and, as every internet request does,
        your internet address to Open Food Facts, a free public food database kept by a non-profit. Nothing else is sent, and nothing at any other
        time. A VPN hides the address. Food from most countries is there; a barcode you have named yourself is answered from this device.
      </div>
    </ControlsPage>
  );
}
