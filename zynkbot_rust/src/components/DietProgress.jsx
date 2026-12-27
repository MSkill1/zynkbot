import React, { useEffect, useState, useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import ControlsPage from './ControlsPage';
import { localDay } from './GroceryListModal';

const whole = (v) => Math.round(v || 0).toLocaleString('en-US');
const one = (v) => { const r = Math.round((v || 0) * 10) / 10; return Number.isInteger(r) ? String(r) : r.toFixed(1); };
const shortDay = (day) => new Date(`${day}T12:00:00`).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });

/**
 * The Diet snap-in's Progress page (Matt, 2026-12-06: "we're going to need a separate page
 * to track progress"). Opened from the Food log. Three things, top to bottom:
 *
 * - the last 30 days of calories as bars against the goal, with the days logged and the
 *   daily averages (a day with nothing logged is left out of the averages, not counted as 0);
 * - weight, which is optional and says so (Matt: "I would definitely want it optional ...
 *   You may want to be on a diet without strictly checking your weight all the time"):
 *   nothing asks for it, a box writes one for today, and with two or more a line is drawn;
 * - "Delete food log history" (Matt, 2026-12-17): every entry and every weight, after an
 *   "Are you sure?" that says what goes and what stays. Sync carries the deletion to the
 *   person's other devices.
 * - "Save the log as a file": the whole food log as a spreadsheet file for a doctor or a
 *   dietitian, written to the Zynkbot folder on this device and sent nowhere.
 *
 * Props: userId, onClose, onOpenDay(day) to jump to a day in the Food log, notify.
 */
export default function DietProgress({ userId, onClose, onOpenDay, notify }) {
  const [data, setData] = useState(null);
  const [weight, setWeight] = useState('');
  const [unit, setUnit] = useState('lb');
  const [saved, setSaved] = useState(null);
  const [asking, setAsking] = useState(false);    // the "Are you sure?" of Delete food log history

  const load = useCallback(async () => {
    try {
      const d = await invoke('diet_progress', { userId, days: 30 });
      setData(d);
      const last = d.weights[d.weights.length - 1];
      if (last) setUnit(last.unit);
    } catch (e) { notify?.(`Could not read the progress: ${e}`); }
  }, [userId, notify]);
  useEffect(() => { load(); }, [load]);

  const goals = data?.goals || {};
  const carbsOf = (n) => (goals.net ? Math.max(0, (n.carbs || 0) - (n.fiber || 0)) : (n.carbs || 0));
  const carbWord = goals.net ? 'net carbs' : 'carbs';
  const days = data?.days || [];
  const logged = days.filter(([, , count]) => count > 0);
  const avg = (f) => (logged.length ? logged.reduce((s, [, t]) => s + f(t), 0) / logged.length : 0);
  const max = Math.max(goals.kcal || 0, ...days.map(([, t]) => t.kcal), 1);
  const weights = data?.weights || [];
  // The line is drawn in the unit of the newest weight; an older one in the other unit is converted.
  const inUnit = (w) => (w.unit === unit ? w.value : unit === 'kg' ? w.value / 2.20462 : w.value * 2.20462);

  const saveWeight = async () => {
    const v = parseFloat(String(weight).replace(',', '.'));
    if (!Number.isFinite(v)) return;
    try { await invoke('diet_weight_set', { userId, day: localDay(), value: v, unit }); setWeight(''); await load(); }
    catch (e) { notify?.(String(e)); }
  };
  const removeWeight = async (w) => {
    try { await invoke('diet_weight_delete', { userId, memoryId: w.id }); await load(); }
    catch (e) { notify?.(`Could not remove it: ${e}`); }
  };
  const saveFile = async () => {
    try { setSaved(await invoke('diet_export', { userId, days: null })); }
    catch (e) { notify?.(String(e)); }
  };
  // Every entry and every weight, on this device and through sync on the others (Matt, 2026-12-17).
  const deleteHistory = async () => {
    try {
      const [food, weightsGone] = await invoke('diet_delete_history', { userId });
      setAsking(false); setSaved(null);
      notify?.(`Food log history deleted: ${whole(food)} ${food === 1 ? 'entry' : 'entries'}${weightsGone ? ` and ${whole(weightsGone)} ${weightsGone === 1 ? 'weight' : 'weights'}` : ''}.`);
      await load();
    } catch (e) { notify?.(`The history could not be deleted: ${e}`); }
  };

  const sec = { color: '#bd93f9', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '18px 0 6px' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem' };
  const field = { background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '8px 10px', fontSize: '0.9rem', minWidth: 0 };
  const linkBtn = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.8rem', padding: 0 };
  const btn = { background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '8px 12px', fontWeight: 'bold', cursor: 'pointer' };

  // The weight line: 300 by 90, the days spread by date so a gap in writing shows as a gap.
  const line = () => {
    const pts = weights.map((w) => ({ t: new Date(`${w.day}T12:00:00`).getTime(), v: inUnit(w) }));
    const [t0, t1] = [pts[0].t, pts[pts.length - 1].t];
    const [lo, hi] = [Math.min(...pts.map((p) => p.v)), Math.max(...pts.map((p) => p.v))];
    const x = (t) => 6 + (t1 === t0 ? 144 : ((t - t0) / (t1 - t0)) * 288);
    const y = (v) => 8 + (hi === lo ? 37 : (1 - (v - lo) / (hi - lo)) * 74);
    return (
      <svg viewBox="0 0 300 90" role="img" aria-label={`Weight from ${one(pts[0].v)} to ${one(pts[pts.length - 1].v)} ${unit}`} style={{ width: '100%', height: '90px', background: '#21222c', borderRadius: '6px' }}>
        <polyline fill="none" stroke="#8be9fd" strokeWidth="2" points={pts.map((p) => `${x(p.t).toFixed(1)},${y(p.v).toFixed(1)}`).join(' ')} />
        {pts.map((p, i) => <circle key={i} cx={x(p.t)} cy={y(p.v)} r="2.5" fill="#8be9fd" />)}
      </svg>
    );
  };
  const first = weights[0];
  const last = weights[weights.length - 1];
  const moved = first && last && first !== last ? inUnit(last) - inUnit(first) : null;

  return (
    <ControlsPage icon="📈" title="Progress" accent="#50fa7b" zIndex={1250} closeLabel="Back to the food log" onClose={onClose}
      subtitle={data ? `${logged.length} of the last ${days.length} days logged` : 'Loading…'}>
      <div style={sec}>Thirty days</div>
      <div style={{ display: 'flex', alignItems: 'flex-end', gap: '2px', height: '80px', background: '#21222c', borderRadius: '6px', padding: '4px', position: 'relative' }}>
        {goals.kcal ? <div aria-hidden="true" style={{ position: 'absolute', left: 0, right: 0, bottom: `${4 + (goals.kcal / max) * 72}px`, borderTop: '1px dashed #6272a4' }} /> : null}
        {days.map(([d, t, count]) => (
          <button key={d} type="button" onClick={() => onOpenDay?.(d)} title={`${shortDay(d)}: ${count ? `${whole(t.kcal)} kcal` : 'nothing logged'}`}
            aria-label={`${shortDay(d)}: ${count ? `${whole(t.kcal)} kcal, ${one(carbsOf(t))} g ${carbWord}` : 'nothing logged'}`}
            style={{ flex: 1, minWidth: 0, height: '72px', display: 'flex', alignItems: 'flex-end', background: 'none', border: 'none', padding: 0, cursor: 'pointer' }}>
            <span style={{ display: 'block', width: '100%', height: `${count ? Math.max(3, (t.kcal / max) * 100) : 0}%`, background: goals.kcal && t.kcal > goals.kcal ? '#ff5555' : '#8be9fd', borderRadius: '2px 2px 0 0' }} />
          </button>
        ))}
      </div>
      <div style={{ ...small, marginTop: '4px' }}>Calories for each day{goals.kcal ? ', with your goal as the dashed line' : ''}. Tap a day to open it.</div>
      {logged.length > 0 ? (
        <div style={{ fontSize: '0.9rem', marginTop: '8px' }}>
          On the days you logged, the average was <b>{whole(avg((t) => t.kcal))} kcal</b>{goals.kcal ? ` (goal ${whole(goals.kcal)})` : ''} and{' '}
          <b>{one(avg(carbsOf))} g {carbWord}</b>{goals.carbs ? ` (goal ${one(goals.carbs)})` : ''}, with {one(avg((t) => t.protein))} g protein and {one(avg((t) => t.fat))} g fat.
        </div>
      ) : <div style={{ ...small, marginTop: '8px' }}>Nothing logged in these days yet.</div>}

      <div style={sec}>Weight, if you want it</div>
      <div style={small}>
        This part is optional, and nothing here will ask you for it. Plenty of people follow a way of eating without stepping on a scale every day.
        If the number helps you, write it down when you like and it is drawn below.
      </div>
      <div style={{ display: 'flex', gap: '8px', alignItems: 'center', marginTop: '8px' }}>
        <input type="text" inputMode="decimal" value={weight} aria-label="Weight today" placeholder="Today's weight" onChange={(e) => setWeight(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') saveWeight(); }} style={{ ...field, width: '130px' }} />
        <select className="dark-select" value={unit} aria-label="Unit" onChange={(e) => setUnit(e.target.value)} style={{ ...field, colorScheme: 'dark' }}>
          <option value="lb">lb</option><option value="kg">kg</option>
        </select>
        <button type="button" style={{ ...btn, opacity: weight.trim() ? 1 : 0.5 }} disabled={!weight.trim()} onClick={saveWeight}>Save</button>
      </div>
      {weights.length >= 2 && <div style={{ marginTop: '10px' }}>{line()}</div>}
      {moved !== null && (
        <div style={{ fontSize: '0.9rem', marginTop: '6px' }}>
          {one(inUnit(first))} {unit} on {shortDay(first.day)}, {one(inUnit(last))} {unit} on {shortDay(last.day)}: {Math.abs(moved) < 0.05 ? 'no change' : `${one(Math.abs(moved))} ${unit} ${moved < 0 ? 'down' : 'up'}`}.
        </div>
      )}
      {weights.slice(-5).reverse().map((w) => (
        <div key={w.id} style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem', borderBottom: '1px solid #2b2d3a', padding: '5px 2px' }}>
          <span>{shortDay(w.day)}</span>
          <span>{one(w.value)} {w.unit} <button type="button" style={{ ...linkBtn, color: '#ff5555', marginLeft: '10px' }} aria-label={`Remove the weight of ${shortDay(w.day)}`} onClick={() => removeWeight(w)}>Remove</button></span>
        </div>
      ))}

      <div style={sec}>For your doctor or dietitian</div>
      <button type="button" style={btn} onClick={saveFile}>Save the log as a file</button>
      <div style={{ ...small, marginTop: '6px' }}>
        {saved
          ? <>Saved {whole(saved.entries)} entries as <b>{saved.name}</b>, {saved.on_phone ? 'in Zynkbot in the phone\'s Files app' : `in the Zynkbot folder of your Documents (${saved.path})`}. It opens in any spreadsheet program. Send it yourself, however you like.</>
          : <>A spreadsheet file with every entry and its numbers{weights.length ? ', and your weights' : ''}. It is written on this device and sent nowhere.</>}
      </div>

      <div style={sec}>Your history</div>
      {!asking
        ? <button type="button" style={{ ...btn, background: 'transparent', border: '1px solid #ff5555', color: '#ff5555' }} onClick={() => setAsking(true)}>Delete food log history</button>
        : (
          <div role="alertdialog" aria-label="Delete food log history" style={{ border: '1px solid #ff5555', borderRadius: '10px', padding: '12px' }}>
            <div style={{ fontWeight: 'bold', marginBottom: '6px' }}>Are you sure?</div>
            <div style={{ fontSize: '0.9rem', marginBottom: '10px' }}>
              This deletes every food entry and every weight in your food log, on this device and on your synced devices. It cannot be undone. Your goals, favorites and My foods stay.
            </div>
            <div style={{ display: 'flex', gap: '10px', flexWrap: 'wrap' }}>
              <button type="button" style={{ ...btn, background: '#ff5555', color: '#fff', border: 'none' }} onClick={deleteHistory}>Yes, delete my history</button>
              <button type="button" style={{ ...btn, background: 'transparent', border: '1px solid #9aa5c4', color: '#f8f8f2' }} onClick={() => setAsking(false)}>Cancel</button>
            </div>
          </div>
        )}
      <div style={{ ...small, marginTop: '6px' }}>To keep a copy first, save the log as a file above.</div>
    </ControlsPage>
  );
}
