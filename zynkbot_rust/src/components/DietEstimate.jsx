import React, { useEffect, useRef, useState, useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, emit } from '@tauri-apps/api/event';
import ControlsPage from './ControlsPage';

/** The food log's button asks through this (DietModal): a click is the person's own ask. */
export const ASK_EVENT = 'zynk-diet-estimate';

const whole = (v) => Math.round(v || 0).toLocaleString();
const one = (v) => { const r = Math.round((v || 0) * 10) / 10; return Number.isInteger(r) ? String(r) : r.toFixed(1); };

/**
 * An estimate for a dish no table has (Matt, 2026-12-08: "let a cloud model estimate a
 * home-cooked dish the table lacks, but make sure that you have a pop-up of the results for
 * approval"). When something is logged with no numbers the core says so
 * ("diet-estimate-wanted"); if the model chosen for the conversation is a cloud one, it is
 * asked (diet_estimate) and what it says is shown here. Nothing is counted until
 * "Use these numbers" is tapped; "No thanks" leaves the entry without numbers. With a
 * model on the device chosen, nothing is sent anywhere unless the person taps the button on
 * the entry in the food log, which arrives here as ASK_EVENT. The button is also on an entry
 * the table only guessed at; then the pop-up shows the guess beside the estimate.
 *
 * Props: on (the Diet snap-in is enabled), backend (the model chosen), notify.
 */
export default function DietEstimate({ on, backend, notify }) {
  const [queue, setQueue] = useState([]);
  const asked = useRef(new Set());
  const chosen = useRef(backend);
  chosen.current = backend;

  const ask = useCallback(async (entry, byHand) => {
    if (!entry || entry.id == null) return;
    if (!byHand && asked.current.has(entry.id)) return;
    asked.current.add(entry.id);
    if (byHand) notify?.(`Asking for an estimate of ${entry.food}...`);
    try {
      const est = await invoke('diet_estimate', { memoryId: entry.id, backend: chosen.current || 'local', any: !!byHand });
      setQueue((q) => (q.some((x) => x.id === est.id) ? q : [...q, est]));
    } catch (e) {
      // Asked for by the app itself: no estimate is no news, the entry just stays as it is.
      if (byHand) notify?.(`No estimate: ${e}`);
    }
  }, [notify]);

  useEffect(() => {
    if (!on) return undefined;
    let un = null; let gone = false;
    listen('diet-estimate-wanted', (ev) => ask(ev.payload, false)).then((u) => { if (gone) u(); else un = u; });
    const byHand = (ev) => ask(ev.detail, true);
    window.addEventListener(ASK_EVENT, byHand);
    return () => { gone = true; if (un) un(); window.removeEventListener(ASK_EVENT, byHand); };
  }, [on, ask]);

  const est = queue[0];
  if (!on || !est) return null;
  const next = () => setQueue((q) => q.slice(1));
  const use = async () => {
    const n = est.numbers;
    try {
      await invoke('diet_update', { memoryId: est.id, change: { kcal: n.kcal, protein: n.protein, fat: n.fat, carbs: n.carbs, fiber: n.fiber } });
      emit('kit-items-changed', { kits: ['diet'] }).catch(() => {});
      notify?.(`Saved. ${est.food} is counted this way from now on. You can change the numbers in the food log.`);
    } catch (e) { notify?.(`Could not save the estimate: ${e}`); }
    next();
  };
  const what = est.amount ? `${est.amount} ${est.food}` : est.food;
  const btn = { flex: 1, padding: '12px', borderRadius: '10px', border: 'none', fontSize: '0.95rem', fontWeight: 'bold', cursor: 'pointer' };
  const small = { fontSize: '0.85rem', color: '#a9adc1' };

  return (
    <ControlsPage icon="🥗" title={`An estimate for ${est.food}`} accent="#50fa7b" size="small" zIndex={2400} dismissOnOutside={false} closeLabel="No thanks" onClose={next}>
      {est.counted_as
        ? <p style={{ margin: '0 0 10px' }}>The food table was not sure about {what}: it counted it as "{est.counted_as}", {whole(est.counted_kcal)} kcal. {est.model} says this instead. Nothing changes unless you say so.</p>
        : <p style={{ margin: '0 0 10px' }}>The food table has no numbers for {what}, so I asked {est.model}. Nothing is counted unless you say so.</p>}
      <div style={{ background: '#21222c', borderRadius: '10px', padding: '12px', margin: '0 0 10px' }}>
        <div style={{ fontSize: '1.3rem', fontWeight: 'bold' }}>{whole(est.numbers.kcal)} kcal</div>
        <div style={{ marginTop: '4px' }}>
          Carbs {one(est.numbers.carbs)} g · Fiber {one(est.numbers.fiber)} g · Protein {one(est.numbers.protein)} g · Fat {one(est.numbers.fat)} g
        </div>
        {est.basis && <div style={{ ...small, marginTop: '6px' }}>{est.model} assumed: {est.basis}.</div>}
      </div>
      <p style={{ ...small, margin: '0 0 14px' }}>This is an estimate, not a label. If you use it, {est.food} is counted this way next time too.</p>
      <div style={{ display: 'flex', gap: '10px' }}>
        <button type="button" onClick={use} style={{ ...btn, background: '#50fa7b', color: '#282a36' }}>Use these numbers</button>
        <button type="button" onClick={next} style={{ ...btn, background: '#44475a', color: '#f8f8f2' }}>No thanks</button>
      </div>
    </ControlsPage>
  );
}
