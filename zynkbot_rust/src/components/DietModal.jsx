import React, { useEffect, useState, useCallback, useRef } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ASK_EVENT } from './DietEstimate';
import ControlsPage from './ControlsPage';
import { KitVoiceButton } from './VoiceCommands';
import OwnModelNote, { DIET_NOTE, isOwnModel } from './OwnModelNote';
import KitMic, { withSaid, asItem } from './KitMic';
import DietProgress from './DietProgress';
import { localDay } from './GroceryListModal';

const MEALS = ['breakfast', 'lunch', 'dinner', 'snack'];
const whole = (v) => Math.round(v || 0).toLocaleString('en-US');
const one = (v) => { const r = Math.round((v || 0) * 10) / 10; return Number.isInteger(r) ? String(r) : r.toFixed(1); };
const shift = (day, by) => { const d = new Date(`${day}T12:00:00`); d.setDate(d.getDate() + by); return localDay(d); };
const dayName = (day) => {
  const today = localDay();
  if (day === today) return 'Today';
  if (day === shift(today, -1)) return 'Yesterday';
  return new Date(`${day}T12:00:00`).toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
};
/** The four numbers the log shows, in the order they are shown. `limit`: going over is the thing to see. */
const ROWS = [
  { id: 'kcal', label: 'Calories', unit: '', fmt: whole, limit: true },
  { id: 'carbs', label: 'Carbs', unit: ' g', fmt: one, limit: true },
  { id: 'protein', label: 'Protein', unit: ' g', fmt: one, limit: false },
  { id: 'fat', label: 'Fat', unit: ' g', fmt: one, limit: false },
];

/**
 * The Diet snap-in's window (first cut, 2026-12-06; Matt: "put them in a chart showing the
 * daily's usage with goals that you set"). A day of the food log as four bars against the
 * goals, the entries by meal, a box to add one, the last seven days, and the goals.
 *
 * - The numbers are the app's: diet.rs looks each food up in the USDA table. An entry the
 *   table was not sure of says "check this"; one the table does not have says "no numbers
 *   yet". Tapping an entry opens it: the amount, another food from the table, or numbers
 *   typed from the package.
 * - Goals are the kit's answers (kit_diet_answers, which sync), saved the way the Kitchen
 *   window saves its lists.
 * - Carbs are counted net of fiber when the goals say so (goals.net: on by itself for keto
 *   and low carb, or the tick box in the goals; Matt, 2026-12-06). The carb bar is then
 *   "Net carbs" with the sum under it, and fiber has a line of its own either way.
 * - Numbers typed for an entry, or a food picked by hand, are kept for the next time that
 *   food is logged; "Forget my numbers for this food" goes back to the table.
 * - "Look up packaged foods online" (Matt, 2026-12-06) is the one thing here that can send
 *   anything off the device, so it is a tick box with what it sends said under it, off
 *   until ticked. On, a food the table has no sure answer for is looked up at Open Food
 *   Facts when it is logged, and an entry has "Look up online" (a name or a barcode's
 *   digits). A product picked is kept for that food, so the next log asks nobody.
 * - On the phone, with the lookup on, "Scan a barcode" opens the app's own scanner
 *   (ScanActivity.kt through window.AndroidBarcode; the picture is read inside the app).
 *   The number goes to the same lookup, the product is shown, and Add logs it by servings.
 *   A number typed into the add box is looked up the same way (it used to be logged as a
 *   food named after the number). The card always shows the number that was read.
 * - A food logged with no brand named is not given a product by the app: the entry says
 *   how many match online and a tap opens them to choose. With the lookup off, an entry
 *   without sure numbers offers "Look this up online?", which shows what a lookup sends
 *   and turns it on (the tick box itself stays at the bottom, in one place).
 * - "My foods" lists what is kept for foods (corrections, products) with a way to forget
 *   each; "Progress" opens DietProgress.jsx (thirty days, optional weight, the log as a file).
 * - Without the Kitchen kit one line recommends it; nothing here needs it.
 *
 * Props: kit (from list_kits), userId, kitchenOn, onClose, onChanged, notify.
 */
// Under the grey estimate button when no cloud model has a key (Matt, 2026-12-09).
export const NO_ESTIMATE_NOTE = "The model on this device is not advanced enough to estimate this. Add a cloud model's key under System Controls → Current Model, or type the numbers in below.";

export default function DietModal({ kit, userId, kitchenOn, onClose, onChanged, notify, backend }) {
  const [day, setDay] = useState(localDay());
  const [view, setView] = useState(null);
  const [text, setText] = useState('');
  // The box is the size of a conversation's and has its Copy and Clear, and Add ends a
  // dictation that is still running (Matt, 2026-12-27: "It should be a conversation window
  // since that's what we're going to be using it for now ... you should be able to see a
  // whole sentence in it. It should also have the copy and clear buttons ... And if you're
  // dictating and you hit send, it should automatically send it.").
  const micRef = useRef(null);
  const boxRef = useRef(null);
  const finishing = useRef(false);
  const [dictating, setDictating] = useState(false);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    const on = (e) => setDictating(!!(e.detail && e.detail.active));
    window.addEventListener('zynkbot:dictation', on);
    return () => window.removeEventListener('zynkbot:dictation', on);
  }, []);
  const copyText = async () => {
    if (!text) return;
    try { await navigator.clipboard.writeText(text); }
    catch (_) { const el = boxRef.current; if (el) { el.focus(); el.select(); try { document.execCommand('copy'); } catch (__) {} } }
    setCopied(true); setTimeout(() => setCopied(false), 1500);
  };
  const [meal, setMeal] = useState('');
  const [open, setOpen] = useState(null);          // id of the entry being changed
  const [edit, setEdit] = useState({});
  const [alts, setAlts] = useState(null);
  const [scanned, setScanned] = useState(null);    // a barcode just scanned: { code, busy } then { product, amount } or { error }
  const canScan = typeof window !== 'undefined' && !!window.AndroidBarcode;
  const [look, setLook] = useState(null);          // the online lookup of the open entry: { text, busy, found, error }
  const [offer, setOffer] = useState(null);        // id of the entry whose "Look this up online?" is open (lookup off)
  // The cloud model an estimate would be asked of: undefined until known, null when there is
  // none (the button is grey then, with NO_ESTIMATE_NOTE under it), else its name.
  const [estimateModel, setEstimateModel] = useState(undefined);
  useEffect(() => {
    let gone = false;
    invoke('diet_estimate_model', { backend: backend || null })
      .then((name) => { if (!gone) setEstimateModel(name || null); })
      .catch(() => { if (!gone) setEstimateModel(undefined); });
    return () => { gone = true; };
  }, [backend]);
  const [myFoods, setMyFoods] = useState(null);    // null: closed; a list: open
  // Favorites: foods kept to log again with one tap, whether or not they are in the log
  // (Matt, 2026-12-06: he took a looked-up dish out of the log and wanted it kept).
  const [favs, setFavs] = useState([]);
  // Closed each time the food log is opened (Matt, 2026-12-08); it was remembered on the device before.
  const [favsOpen, setFavsOpen] = useState(false);
  const [progressOpen, setProgressOpen] = useState(false);
  const [goalsOpen, setGoalsOpen] = useState(false);
  const [answers, setAnswers] = useState(kit.answers || {});
  useEffect(() => { setAnswers(kit.answers || {}); }, [kit.answers]);

  const load = useCallback(async () => {
    // The week strip ends today; only a day further back than that moves it.
    const today = localDay();
    const weekEnd = day >= shift(today, -6) ? today : day;
    try { setView(await invoke('diet_view', { userId, day, weekEnd })); } catch (e) { notify?.(`Could not read the food log: ${e}`); }
    try { setFavs(await invoke('diet_favorites', { userId })); } catch (_) { /* an older core: no favorites */ }
  }, [userId, day, notify]);
  useEffect(() => { load(); }, [load]);
  useEffect(() => {
    const uns = [];
    listen('kit-items-changed', () => load()).then((u) => uns.push(u));
    listen('zynksync-memories-updated', () => load()).then((u) => uns.push(u));
    return () => { uns.forEach((u) => u()); };
  }, [load]);

  // The number under a barcode, as typed or scanned: 8 to 14 digits, spaces and dashes aside.
  const barcodeIn = (t) => { const d = t.replace(/[\s-]/g, ''); return /^\d{8,14}$/.test(d) ? d : null; };
  const lookUpCode = async (code) => {
    setScanned({ code, busy: true });
    try {
      const found = await invoke('diet_online_search', { text: code });
      setScanned(found.length ? { code, product: found[0], amount: '1' }
        : { code, error: `Open Food Facts does not have the barcode ${code}. If that is not the number under the bars, scan again; otherwise type the food's name in the box above.` });
    } catch (err) { setScanned({ code, error: String(err) }); }
  };
  const add = async () => {
    // Add while the mic is on: the recording ends here and what was said goes in with what
    // is in the box, the way Send works in the conversation. A second tap while the
    // transcript is awaited does nothing.
    let said = '';
    if (window.__dictationActive && micRef.current?.finishRecording) {
      if (finishing.current) return;
      finishing.current = true;
      try { said = asItem(await micRef.current.finishRecording()); } catch (_) { said = ''; } finally { finishing.current = false; }
    }
    const t = (said ? withSaid(text, said) : text).trim();
    if (!t) return;
    const code = barcodeIn(t);
    if (code) {
      if (!goals.online) { notify?.('That looks like the number under a barcode. Check "Look up packaged foods online" at the bottom of this page and it will be looked up.'); return; }
      setText(''); lookUpCode(code); return;
    }
    setText('');
    try { await invoke('diet_log', { userId, text: t, meal: meal || null, day, backend: backend || null }); await load(); }
    catch (e) { notify?.(`Could not log ${t}: ${e}`); setText(t); }
  };
  const scan = async () => {
    const code = await new Promise((resolve) => { window.__scanResolve = resolve; try { window.AndroidBarcode.scan(); } catch (_) { resolve(null); } });
    if (!code) return;                                // cancelled, or the camera was refused
    lookUpCode(code);
  };
  const addScanned = async () => {
    try { await invoke('diet_log_product', { userId, product: scanned.product, amount: scanned.amount || '1', meal: meal || null, day }); setScanned(null); await load(); }
    catch (err) { notify?.(`Could not log ${scanned.product.name}: ${err}`); }
  };
  const openEntry = (e) => {
    if (open === e.id) { setOpen(null); return; }
    setOpen(e.id); setAlts(null); setOffer(null);
    // Products to choose from were found when this was logged: open them at once. An
    // estimate keeps that offer (KI-162): a label's numbers beat an estimate once one is picked.
    if (goals.online && e.choices > 0 && (unsure(e) || isEstimate(e))) lookUpText(e.food); else setLook(null);
    setEdit({ meal: e.meal, amount: e.amount, kcal: whole(e.numbers.kcal).replace(/,/g, ''), carbs: one(carbsOf(e.numbers)), protein: one(e.numbers.protein), fat: one(e.numbers.fat) });
  };
  const change = async (e, c) => {
    try { await invoke('diet_update', { memoryId: e.id, change: c }); setOpen(null); await load(); }
    catch (err) { notify?.(`Could not change ${e.food}: ${err}`); }
  };
  const num = (v) => { const n = parseFloat(String(v).replace(',', '.')); return Number.isFinite(n) && n >= 0 ? n : null; };
  const saveEntry = (e) => {
    const typed = { kcal: num(edit.kcal), carbs: num(edit.carbs), protein: num(edit.protein), fat: num(edit.fat) };
    const was = { kcal: Math.round(e.numbers.kcal), carbs: parseFloat(one(carbsOf(e.numbers))), protein: parseFloat(one(e.numbers.protein)), fat: parseFloat(one(e.numbers.fat)) };
    const numbersChanged = ROWS.some((r) => typed[r.id] !== null && typed[r.id] !== was[r.id]);
    // With net carbs the box holds the net figure: typed, it is the entry's carbs with no
    // fiber to take off; left alone, the entry keeps its carbs and fiber as they were.
    if (goals.net) {
      if (typed.carbs !== null && typed.carbs !== was.carbs) typed.fiber = 0;
      else typed.carbs = null;
    }
    // Numbers typed by hand win; otherwise a new amount is worked out from the table again.
    // The meal moves with whatever else changed, or by itself.
    const toMeal = edit.meal && edit.meal !== e.meal ? edit.meal : undefined;
    if (numbersChanged) change(e, { ...typed, amount: edit.amount !== e.amount ? edit.amount : undefined, meal: toMeal });
    else if (edit.amount !== e.amount) change(e, { amount: edit.amount, meal: toMeal });
    // Save on an estimate left as it stands keeps it (Matt, 2026-12-18: he opened one, pressed
    // Save, and it was an estimate still). Until then only three colored words in the sentence
    // under the form did that, and they did not look like something to tap.
    else if (isEstimate(e)) keepEstimate(e, toMeal);
    else if (toMeal) change(e, { meal: toMeal });
    else setOpen(null);
  };
  const sameFood = (f, e) => f.food.trim().toLowerCase() === e.food.trim().toLowerCase() && (f.amount || '').trim().toLowerCase() === (e.amount || '').trim().toLowerCase();
  const keepFav = async (e) => {
    try { await invoke('diet_favorite_keep', { userId, memoryId: e.id }); notify?.(`${e.food} is in your favorites. It stays there if you remove this entry.`); setFavs(await invoke('diet_favorites', { userId })); }
    catch (err) { notify?.(`Could not keep ${e.food}: ${err}`); }
  };
  const forgetFav = async (f) => {
    try { await invoke('diet_favorite_forget', { userId, memoryId: f.id }); setFavs(await invoke('diet_favorites', { userId })); }
    catch (err) { notify?.(`Could not take ${f.food} out of your favorites: ${err}`); }
  };
  const logFav = async (f) => {
    try { await invoke('diet_favorite_log', { userId, memoryId: f.id, meal: meal || null, day }); await load(); }
    catch (err) { notify?.(`Could not log ${f.food}: ${err}`); }
  };
  const toggleFavs = () => setFavsOpen((v) => !v);
  const remove = async (e) => {
    try { await invoke('diet_delete', { memoryId: e.id }); setOpen(null); await load(); }
    catch (err) { notify?.(`Could not remove ${e.food}: ${err}`); }
  };
  const forgetOwn = async (e) => {
    try { await invoke('diet_forget_own', { userId, food: e.food, memoryId: e.id }); notify?.(`Forgotten. ${e.food} is counted from the food table again, this entry included.`); setOpen(null); await load(); }
    catch (err) { notify?.(`Could not forget the numbers for ${e.food}: ${err}`); }
  };
  // One request for each press of Search, never as the person types (the service asks for that).
  const lookUp = async () => {
    const t = (look?.text || '').trim();
    if (!t || look?.busy) return;
    setLook({ ...look, busy: true, error: null });
    try { const found = await invoke('diet_online_search', { text: t }); setLook((l) => (l ? { ...l, busy: false, found } : l)); }
    catch (err) { setLook((l) => (l ? { ...l, busy: false, found: null, error: String(err) } : l)); }
  };
  const lookUpText = async (t) => {
    setLook({ text: t, busy: true, found: null, error: null });
    try { const found = await invoke('diet_online_search', { text: t }); setLook((l) => (l ? { ...l, busy: false, found } : l)); }
    catch (err) { setLook((l) => (l ? { ...l, busy: false, found: null, error: String(err) } : l)); }
  };
  // "Look this up online?" on an entry while the lookup is off: yes turns it on and looks.
  const turnOnAndLookUp = async (e) => {
    await saveGoals({ ...answers, online: 'yes' });
    setOffer(null); setOpen(e.id); setAlts(null);
    setEdit({ meal: e.meal, amount: e.amount, kcal: whole(e.numbers.kcal).replace(/,/g, ''), carbs: one(carbsOf(e.numbers)), protein: one(e.numbers.protein), fat: one(e.numbers.fat) });
    lookUpText(e.food);
  };
  const openMyFoods = async () => {
    if (myFoods) { setMyFoods(null); return; }
    try { setMyFoods(await invoke('diet_own_foods', { userId })); } catch (err) { notify?.(`Could not read your foods: ${err}`); }
  };
  const forgetFood = async (f) => {
    try { await invoke('diet_forget_own', { userId, food: f.food, memoryId: null }); setMyFoods(await invoke('diet_own_foods', { userId })); }
    catch (err) { notify?.(`Could not forget ${f.food}: ${err}`); }
  };
  const pickProduct = async (e, product) => {
    try { await invoke('diet_online_apply', { memoryId: e.id, product }); setOpen(null); await load(); }
    catch (err) { notify?.(`Could not use that product: ${err}`); }
  };
  const showAlts = async (e) => { try { setAlts(await invoke('diet_alternatives', { food: e.food })); } catch (_) { setAlts([]); } };
  const saveGoals = async (next) => {
    setAnswers(next);
    try { await invoke('set_kit_enabled', { kitId: kit.id, enabled: true, answers: next }); onChanged?.(); await load(); }
    catch (e) { notify?.(`Could not save the goals: ${e}`); }
  };

  const goals = view?.goals || {};
  // Carbs as this person counts them: less fiber (never below zero) with net carbs on.
  const carbsOf = (n) => (goals.net ? Math.max(0, (n.carbs || 0) - (n.fiber || 0)) : (n.carbs || 0));
  const carbWord = goals.net ? 'net carbs' : 'carbs';
  const raw = view?.day.total || { kcal: 0, carbs: 0, protein: 0, fat: 0, fiber: 0 };
  const total = { ...raw, carbs: carbsOf(raw) };
  const entries = view?.day.entries || [];
  const empty = entries.filter((e) => e.source === 'none');     // logged with no numbers
  const anyGoal = ROWS.some((r) => goals[r.id]);
  const weekMax = Math.max(goals.kcal || 0, ...(view?.week || []).map(([, t]) => t.kcal), 1);

  const sec = { color: '#bd93f9', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '16px 0 6px' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem' };
  const field = { background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '8px 10px', fontSize: '0.9rem', minWidth: 0 };
  const linkBtn = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.8rem', padding: 0 };
  const boxBtn = { height: '28px', padding: '0 10px', background: 'linear-gradient(135deg, #6272a4 0%, #44475a 100%)', color: '#f8f8f2', border: 'none', borderRadius: '6px', cursor: 'pointer', fontWeight: 'bold', fontSize: '0.7rem', display: 'flex', alignItems: 'center', gap: '4px', whiteSpace: 'nowrap' };
  const btn = { background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '8px 12px', fontWeight: 'bold', cursor: 'pointer' };
  const opt = { background: '#282a36', color: '#f8f8f2' };
  const arrow = { background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '8px', padding: '6px 14px', fontSize: '1.1rem', cursor: 'pointer' };

  /** An entry whose numbers are missing or a guess: the ones a lookup would help. */
  const unsure = (e) => e.source === 'none' || e.source === 'guess';
  /** An entry whose numbers a cloud model estimated (KI-156): used for that entry only. */
  const isEstimate = (e) => String(e.matched || '').startsWith('estimate by ');
  // An estimate the person has looked at and finds right is kept the way numbers typed by
  // hand are, for the next time the food is logged (Matt, 2026-12-09: "if the user goes in
  // and looks at it, they should be able to save it if it's correct"). The entry's own
  // numbers go back as they are, fiber included, so nothing is rounded or lost on the way.
  const keepEstimate = async (e, toMeal) => {
    const n = e.numbers;
    try {
      await invoke('diet_update', { memoryId: e.id, change: { kcal: n.kcal, carbs: n.carbs, protein: n.protein, fat: n.fat, fiber: n.fiber, ...(toMeal ? { meal: toMeal } : {}) } });
      notify?.(`Kept. These numbers are used each time you log ${e.food}.`);
      setOpen(null); await load();
    } catch (err) { notify?.(`Could not keep the numbers for ${e.food}: ${err}`); }
  };

  const bar = (r) => {
    const goal = goals[r.id];
    // What is left is worked out from the numbers as shown, so 317 of 2,500 leaves 2,183.
    const v = parseFloat(r.fmt(total[r.id] || 0).replace(/,/g, ''));
    const over = goal && v > goal;
    const colour = over ? (r.limit ? '#ff5555' : '#50fa7b') : '#8be9fd';
    return (
      <div key={r.id} style={{ marginBottom: '10px' }} role="group" aria-label={r.label}>
        <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.9rem' }}>
          <span>{r.id === 'carbs' && goals.net ? 'Net carbs' : r.label}</span>
          <span style={{ color: over && r.limit ? '#ff5555' : undefined }}>
            {r.fmt(v)}{goal ? ` of ${r.fmt(goal)}` : ''}{r.unit}
            {goal ? <span style={small}>{over ? `  ${r.fmt(v - goal)}${r.unit} over` : `  ${r.fmt(goal - v)}${r.unit} left`}</span> : null}
          </span>
        </div>
        {goal ? (
          <div style={{ height: '10px', background: '#2b2d3a', borderRadius: '5px', overflow: 'hidden', marginTop: '3px' }}>
            <div style={{ width: `${Math.min(100, (v / goal) * 100)}%`, height: '100%', background: colour }} />
          </div>
        ) : null}
      </div>
    );
  };

  const entryRow = (e) => {
    const what = e.amount ? `${e.amount} ${e.food}` : e.food;
    return (
      <div key={e.id} style={{ borderBottom: '1px solid #2b2d3a', padding: '7px 2px' }}>
        <button type="button" onClick={() => openEntry(e)} aria-expanded={open === e.id}
          style={{ display: 'flex', justifyContent: 'space-between', gap: '10px', width: '100%', background: 'none', border: 'none', color: 'inherit', font: 'inherit', textAlign: 'left', padding: 0, cursor: 'pointer' }}>
          <span style={{ overflowWrap: 'anywhere' }}>{what}</span>
          <span style={{ whiteSpace: 'nowrap', color: e.source === 'none' ? '#ffb86c' : undefined }}>
            {e.source === 'none' ? 'no numbers yet' : `${whole(e.numbers.kcal)} kcal · ${one(carbsOf(e.numbers))} g ${carbWord}`}
            <span aria-hidden="true" style={{ color: '#6272a4', marginLeft: '8px' }}>{open === e.id ? '▾' : '›'}</span>
          </span>
        </button>
        {e.source === 'guess' && <div style={{ ...small, color: '#ffb86c' }}>Check this: counted as "{e.matched}"</div>}
        {isEstimate(e) && <div style={{ ...small, color: '#ffb86c' }}>An {e.matched}. Tap to change it or keep it.</div>}
        {isEstimate(e) && goals.online && e.choices > 0 && open !== e.id && (
          <div style={{ ...small, color: '#ffb86c' }}>{e.choices === 1 ? 'One product online also matches.' : 'Several products online also match.'} Tap to use a label's numbers instead.</div>
        )}
        {unsure(e) && goals.online && e.choices > 0 && open !== e.id && (
          <div style={{ ...small, color: '#ffb86c' }}>{e.choices === 1 ? 'One product online matches.' : 'Several products online match.'} Tap to choose.</div>
        )}
        {unsure(e) && !goals.online && offer !== e.id && (
          <button type="button" style={linkBtn} onClick={() => setOffer(e.id)}>Look this up online?</button>
        )}
        {offer === e.id && !goals.online && (
          <div style={{ background: '#21222c', borderRadius: '8px', padding: '10px', marginTop: '6px' }}>
            <div style={small}>
              The food table inside the app does not know brands and packaged foods. Open Food Facts, a free public database kept by a non-profit, does.
              A lookup sends the food's name or barcode number and, as every internet request does, your internet address. Nothing else is sent, and nothing at any other time.
              A VPN hides the address. You can turn this off again at the bottom of this page.
            </div>
            <div style={{ display: 'flex', gap: '14px', alignItems: 'center', marginTop: '8px' }}>
              <button type="button" style={btn} onClick={() => turnOnAndLookUp(e)}>Turn it on and look up {e.food}</button>
              <button type="button" style={linkBtn} onClick={() => setOffer(null)}>Not now</button>
            </div>
          </div>
        )}
        {e.source === 'online' && <div style={{ ...small, color: '#ffb86c' }}>Looked up online as {e.matched.replace(/^Open Food Facts:\s*/, '')}{e.grams ? `, ${whole(e.grams)} g` : ''}. If that is not what you ate, tap to pick another.</div>}
        {open === e.id && (
          <div style={{ background: '#21222c', borderRadius: '8px', padding: '10px', marginTop: '6px' }}>
            {e.matched && e.source !== 'guess' && e.source !== 'online' && <div style={small}>Counted as: {e.matched}{e.grams ? `, ${whole(e.grams)} g` : ''}</div>}
            {unsure(e) && (
              <button type="button" disabled={estimateModel === null}
                onClick={() => window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail: { id: e.id, food: e.food, amount: e.amount } }))}
                style={estimateModel === null
                  ? { background: '#2f3140', color: '#6272a4', border: 'none', borderRadius: '8px', padding: '8px 12px', cursor: 'not-allowed', font: 'inherit' }
                  : { background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '8px', padding: '8px 12px', cursor: 'pointer', font: 'inherit' }}>
                Ask a cloud model for an estimate
              </button>
            )}
            {unsure(e) && estimateModel === null && <div style={{ ...small, marginTop: '6px' }}>{NO_ESTIMATE_NOTE}</div>}
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: '8px', marginTop: '8px', alignItems: 'flex-end' }}>
              <label style={{ ...small, display: 'flex', flexDirection: 'column', gap: '2px' }}>Meal
                <select className="dark-select" aria-label="Meal of this entry" value={MEALS.includes(edit.meal) ? edit.meal : ''} onChange={(ev) => setEdit({ ...edit, meal: ev.target.value })}
                  style={{ ...field, padding: '8px 10px', colorScheme: 'dark', cursor: 'pointer' }}>
                  {!MEALS.includes(edit.meal) && <option value="" style={opt}>other</option>}
                  {MEALS.map((m) => <option key={m} value={m} style={opt}>{m}</option>)}
                </select>
              </label>
              <label style={{ ...small, display: 'flex', flexDirection: 'column', gap: '2px' }}>How much
                <input type="text" value={edit.amount ?? ''} onChange={(ev) => setEdit({ ...edit, amount: ev.target.value })} style={{ ...field, width: '110px' }} placeholder="2, 6 oz, 1 cup" />
              </label>
              {ROWS.map((r) => (
                <label key={r.id} style={{ ...small, display: 'flex', flexDirection: 'column', gap: '2px' }}>{r.id === 'carbs' && goals.net ? 'Net carbs' : r.label}
                  <input type="text" inputMode="decimal" aria-label={`${r.label} of this entry`} value={edit[r.id] ?? ''} onChange={(ev) => setEdit({ ...edit, [r.id]: ev.target.value })} style={{ ...field, width: '70px' }} />
                </label>
              ))}
            </div>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: '14px', alignItems: 'center', marginTop: '10px' }}>
              <button type="button" style={btn} onClick={() => saveEntry(e)}>Save</button>
              <button type="button" style={linkBtn} onClick={() => showAlts(e)}>Not the right food?</button>
              {goals.online && <button type="button" style={linkBtn} onClick={() => setLook({ text: e.food, busy: false, found: null, error: null })}>Look up online</button>}
              {favs.some((f) => sameFood(f, e))
                ? <span style={small}><Icon name="star" /> In your favorites</span>
                : <button type="button" style={linkBtn} onClick={() => keepFav(e)}><Icon name="star" /> Add to favorites</button>}
              <button type="button" style={{ ...linkBtn, color: '#ff5555', marginLeft: 'auto' }} onClick={() => remove(e)}>Remove from the log</button>
            </div>
            <div style={{ ...small, marginTop: '8px' }}>
              {e.source === 'online'
                ? <>This product is kept for {e.food}: the next time you log it, nobody is asked. <button type="button" style={linkBtn} onClick={() => forgetOwn(e)}>Forget it for this food</button></>
                : String(e.matched || '').startsWith('your numbers')
                ? <>These are your numbers for {e.food}, used each time you log it. <button type="button" style={linkBtn} onClick={() => forgetOwn(e)}>Forget my numbers for this food</button></>
                : isEstimate(e)
                ? <>An estimate is used for this entry only. If the numbers look right, tap Save, and they are used each time you log {e.food}. Numbers you type here are kept the same way.</>
                : <>Numbers you type here, or another food you pick, are kept for the next time you log {e.food}.</>}
            </div>
            {look && (
              <div style={{ marginTop: '10px' }}>
                <div style={{ display: 'flex', gap: '8px' }}>
                  <input type="text" value={look.text} aria-label="Name or barcode number to look up" placeholder="Name and brand, or the number under the barcode"
                    onChange={(ev) => setLook({ ...look, text: ev.target.value })} onKeyDown={(ev) => { if (ev.key === 'Enter') lookUp(); }} style={{ ...field, flex: 1, minWidth: 0 }} />
                  <button type="button" style={btn} disabled={look.busy} onClick={lookUp}>{look.busy ? 'Looking…' : 'Search'}</button>
                </div>
                <div style={{ ...small, marginTop: '4px' }}>Search sends this text to Open Food Facts, and nothing else.</div>
                {look.error && <div style={{ ...small, color: '#ffb86c', marginTop: '4px' }}>{look.error}</div>}
                {look.found && look.found.length === 0 && <div style={{ ...small, marginTop: '4px' }}>Nothing found. Try the brand with the name, or the number under the barcode.</div>}
                {(look.found || []).map((p) => (
                  <button key={p.code || p.name} type="button" onClick={() => pickProduct(e, p)}
                    style={{ display: 'block', width: '100%', textAlign: 'left', background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '6px 10px', marginTop: '4px', fontSize: '0.85rem', cursor: 'pointer' }}>
                    {p.name}{p.brand && !p.name.toLowerCase().includes(p.brand.toLowerCase()) ? ` · ${p.brand}` : ''}
                    <span style={{ ...small, display: 'block' }}>{p.serving ? `Serving ${p.serving} · ` : ''}{whole(p.per100.kcal)} kcal and {one(p.per100.carbs)} g carbs in 100 g</span>
                  </button>
                ))}
              </div>
            )}
            {alts && (
              <div style={{ marginTop: '8px' }}>
                {alts.length === 0 && <div style={small}>Nothing else in the food table matches. Type the numbers from the package above.</div>}
                {alts.map(([id, name]) => (
                  <button key={id} type="button" onClick={() => change(e, { fdc_id: id, amount: edit.amount })}
                    style={{ display: 'block', width: '100%', textAlign: 'left', background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '6px 10px', marginTop: '4px', fontSize: '0.85rem', cursor: 'pointer' }}>
                    {name}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    );
  };

  return (
    <ControlsPage icon={kit.icon || '🥗'} tour="diet" title="Food log" accent="#50fa7b" zIndex={1200} closeLabel="Close" onClose={onClose}
      subtitle={view ? `${dayName(day)}: ${whole(total.kcal)}${goals.kcal ? ` of ${whole(goals.kcal)}` : ''} kcal` : 'Loading…'}
      introKey="diet_window"
      intro={<>This is what you have eaten, added up. <b>Type or dictate what you ate, and how much</b>, in the box below: "2 eggs, 3 slices of bacon, 1 cup hash browns". With a cloud model chosen, a whole sentence works too: "I had two eggs, three slices of bacon and a cup of hash browns for breakfast". Without an amount, one usual serving is counted. The calories, carbs, protein and fat come from the USDA food table inside the app, not from the AI. <b>Tap an entry</b> to change the amount, pick a different food, type the numbers from a package, or remove it. <b>Set your goals</b> at the bottom, for example 25 grams of carbs on keto, and the bars show how much of the day is left.</>}>
      {isOwnModel(backend) && <OwnModelNote>{DIET_NOTE}</OwnModelNote>}
      <KitVoiceButton section="Diet snap-in" />
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '10px' }}>
        <button type="button" style={arrow} aria-label="The day before" onClick={() => setDay(shift(day, -1))}>‹</button>
        <div style={{ fontWeight: 'bold' }}>{dayName(day)}</div>
        <button type="button" style={{ ...arrow, opacity: day >= localDay() ? 0.35 : 1 }} aria-label="The day after" disabled={day >= localDay()} onClick={() => setDay(shift(day, 1))}>›</button>
      </div>

      <div style={{ marginTop: '14px' }}>
        {ROWS.map(bar)}
        {/* Fiber for the day, and with net carbs the sum it makes (Matt, 2026-12-06). */}
        <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.9rem' }} role="group" aria-label="Fiber">
          <span>Fiber</span><span>{one(raw.fiber)} g</span>
        </div>
        {goals.net && <div style={{ ...small, marginTop: '4px' }}>Net carbs: {one(raw.carbs)} g carbs less {one(raw.fiber)} g fiber is {one(total.carbs)} g.</div>}
      </div>
      {view && !anyGoal && <div style={small}>No goals set yet. <button type="button" style={linkBtn} onClick={() => setGoalsOpen(true)}>Set your goals</button> to see how much of the day is left.</div>}

      <div style={{ position: 'relative', marginTop: '14px' }}>
        <textarea ref={boxRef} value={text} onChange={(e) => setText(e.target.value)} rows={4} placeholder="What did you eat? 2 eggs, 6 oz steak…" aria-label="What did you eat?"
          onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !window.AndroidPaths) { e.preventDefault(); add(); } }}
          style={{ ...field, display: 'block', width: '100%', boxSizing: 'border-box', minHeight: '124px', maxHeight: '220px', resize: 'vertical', padding: '12px', paddingBottom: '48px', fontSize: '1rem', fontFamily: 'inherit', lineHeight: 1.35 }} />
        {/* Copy and Clear, as in the conversation's box: only while there is text. */}
        <div style={{ position: 'absolute', left: '8px', bottom: '8px', display: 'flex', gap: '4px' }}>
          {text.trim() && <button type="button" onClick={copyText} title="Copy the text in the box" style={{ ...boxBtn, background: copied ? '#50fa7b' : boxBtn.background, color: copied ? '#282a36' : '#f8f8f2' }}>{copied ? '✓ Copied' : '⧉ Copy'}</button>}
          {text.trim() && <button type="button" onClick={() => { setText(''); boxRef.current?.focus(); }} title="Clear the text in the box" style={boxBtn}><Icon name="close" /> Clear</button>}
        </div>
        <KitMic ref={micRef} onText={(t) => setText((x) => withSaid(x, t))}
          style={{ position: 'absolute', right: '8px', bottom: '8px', width: '36px', height: '36px', minWidth: '36px', minHeight: '36px', borderRadius: '50%', padding: 0 }} />
      </div>
      <div style={{ display: 'flex', gap: '8px', alignItems: 'center', justifyContent: 'flex-end', marginTop: '8px' }}>
        <select className="dark-select" value={meal} onChange={(e) => setMeal(e.target.value)} aria-label="Meal"
          style={{ ...field, padding: '8px 10px', appearance: 'none', WebkitAppearance: 'none', colorScheme: 'dark', cursor: 'pointer' }}>
          <option value="" style={opt}>Meal ▾</option>
          {MEALS.map((m) => <option key={m} value={m} style={opt}>{m}</option>)}
        </select>
        <button type="button" onClick={add} disabled={!text.trim() && !dictating} style={{ ...btn, padding: '8px 22px', opacity: text.trim() || dictating ? 1 : 0.5 }}>Add</button>
      </div>

      {favs.length > 0 && (
        <div style={{ marginTop: '10px' }}>
          <button type="button" style={{ ...linkBtn, fontSize: '0.9rem' }} aria-expanded={favsOpen} onClick={toggleFavs}>{favsOpen ? '▾' : '▸'} ★ Favorites ({favs.length})</button>
          {favsOpen && favs.map((f) => (
            <div key={f.id} style={{ display: 'flex', alignItems: 'center', gap: '10px', borderBottom: '1px solid #2b2d3a', padding: '6px 2px', fontSize: '0.9rem' }}>
              <span style={{ flex: 1, overflowWrap: 'anywhere' }}>
                {f.amount ? `${f.amount} ` : ''}{f.food}
                <span style={{ ...small, display: 'block' }}>{whole(f.numbers.kcal)} kcal, {one(carbsOf(f.numbers))} g {goals.net ? 'net carbs' : 'carbs'}, {one(f.numbers.protein)} g protein, {one(f.numbers.fat)} g fat</span>
              </span>
              <button type="button" style={{ ...btn, padding: '6px 10px' }} aria-label={`Log ${f.food}`} onClick={() => logFav(f)}>Add</button>
              <button type="button" style={{ ...linkBtn, color: '#ff5555', whiteSpace: 'nowrap' }} aria-label={`Take ${f.food} out of your favorites`} onClick={() => forgetFav(f)}>Forget</button>
            </div>
          ))}
        </div>
      )}

      {goals.online && canScan && !scanned && (
        <div style={{ marginTop: '8px' }}><button type="button" style={{ ...linkBtn, fontSize: '0.9rem' }} onClick={scan}><Icon name="camera" /> Scan a barcode</button></div>
      )}
      {scanned && (
        <div style={{ background: '#21222c', borderRadius: '8px', padding: '10px', marginTop: '8px' }}>
          {scanned.busy && <div style={small}>Looking up barcode {scanned.code}…</div>}
          {scanned.error && <div style={{ ...small, color: '#ffb86c' }}>{scanned.error} <button type="button" style={linkBtn} onClick={() => setScanned(null)}>Close</button></div>}
          {scanned.product && (() => {
            const p = scanned.product;
            const serving = p.serving_g > 0 ? p.serving_g : 100;
            return (
              <>
                <div style={small}>Barcode {scanned.code}</div>
                <div style={{ fontSize: '0.95rem' }}>{p.name}{p.brand && !p.name.toLowerCase().includes(p.brand.toLowerCase()) ? ` · ${p.brand}` : ''}</div>
                <div style={small}>One serving{p.serving ? `, ${p.serving}` : ' of 100 g'}: {whole(p.per100.kcal * serving / 100)} kcal, {one(p.per100.carbs * serving / 100)} g carbs. Compare with the label.</div>
                <div style={{ display: 'flex', gap: '10px', alignItems: 'flex-end', marginTop: '8px' }}>
                  <label style={{ ...small, display: 'flex', flexDirection: 'column', gap: '2px' }}>Servings, or a weight
                    <input type="text" aria-label="How much of the scanned food" value={scanned.amount} onChange={(ev) => setScanned({ ...scanned, amount: ev.target.value })} style={{ ...field, width: '120px' }} placeholder="1, half, 6 oz" />
                  </label>
                  <button type="button" style={btn} onClick={addScanned}>Add to the log</button>
                  <button type="button" style={linkBtn} onClick={() => setScanned(null)}>Cancel</button>
                </div>
              </>
            );
          })()}
        </div>
      )}

      {view && entries.length === 0 && <div style={{ ...small, marginTop: '12px' }}>Nothing logged for {['Today', 'Yesterday'].includes(dayName(day)) ? dayName(day).toLowerCase() : dayName(day)}.</div>}
      {/* An entry with no numbers adds nothing to the day, so the totals are short by it and
          say so (2026-12-09: a dish the food table only guessed at is logged with no numbers
          when no cloud model is there to estimate it). */}
      {empty.length > 0 && (
        <div style={{ ...small, marginTop: '12px', color: '#ffb86c' }}>
          {empty.length === 1 ? `${empty[0].food} has no numbers yet, so the day's totals leave it out. Tap it to fill them in.`
            : `${empty.length} entries have no numbers yet, so the day's totals leave them out. Tap each one to fill them in.`}
        </div>
      )}
      {/* Matt, 2026-12-06: nothing said an entry could be tapped; he found it in a report. */}
      {entries.length > 0 && <div style={{ ...small, textAlign: 'right', margin: '10px 0 -12px', color: '#8a93b8' }}>Tap an entry to change or remove it</div>}
      {MEALS.filter((m) => entries.some((e) => e.meal === m)).map((m) => (
        <div key={m}>
          <div style={sec}>{m}</div>
          {entries.filter((e) => e.meal === m).map(entryRow)}
        </div>
      ))}
      {entries.some((e) => !MEALS.includes(e.meal)) && (
        <div><div style={sec}>Other</div>{entries.filter((e) => !MEALS.includes(e.meal)).map(entryRow)}</div>
      )}

      <div style={sec}>Seven days</div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(7, 1fr)', gap: '6px', alignItems: 'start' }}>
        {(view?.week || []).map(([d, t]) => {
          const over = goals.kcal && t.kcal > goals.kcal;
          return (
            <button key={d} type="button" onClick={() => setDay(d)} aria-label={`${dayName(d)}: ${whole(t.kcal)} kcal, ${one(carbsOf(t))} g ${carbWord}`}
              style={{ background: 'none', border: 'none', color: 'inherit', font: 'inherit', padding: 0, cursor: 'pointer', textAlign: 'center' }}>
              <div style={{ height: '60px', display: 'flex', alignItems: 'flex-end', background: '#21222c', borderRadius: '5px', overflow: 'hidden', outline: d === day ? '1px solid #bd93f9' : 'none' }}>
                <div style={{ width: '100%', height: `${Math.min(100, (t.kcal / weekMax) * 100)}%`, background: over ? '#ff5555' : '#8be9fd' }} />
              </div>
              <div style={{ ...small, fontSize: '0.72rem', marginTop: '2px' }}>{new Date(`${d}T12:00:00`).toLocaleDateString(undefined, { weekday: 'short' })}</div>
              <div style={{ fontSize: '0.72rem' }}>{t.kcal ? whole(t.kcal) : '–'}</div>
              <div style={{ ...small, fontSize: '0.7rem', color: goals.carbs && carbsOf(t) > goals.carbs ? '#ff5555' : small.color }}>{t.kcal ? `${one(carbsOf(t))} g` : ''}</div>
            </button>
          );
        })}
      </div>
      <div style={{ ...small, marginTop: '4px' }}>Calories, with {carbWord} under them. Tap a day to see it.</div>

      <button type="button" onClick={() => setProgressOpen(true)}
        style={{ display: 'flex', justifyContent: 'space-between', width: '100%', background: '#21222c', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '10px 12px', marginTop: '14px', font: 'inherit', fontSize: '0.9rem', cursor: 'pointer' }}>
        <span><Icon name="trend" /> Progress: thirty days, weight if you want it, and the log as a file</span><span aria-hidden="true" style={{ color: '#6272a4' }}>›</span>
      </button>

      <div style={sec}>Your goals</div>
      {!goalsOpen && (
        <div style={{ fontSize: '0.9rem' }}>
          {anyGoal || goals.way ? [goals.way, goals.kcal && `${whole(goals.kcal)} kcal`, goals.carbs && `${one(goals.carbs)} g ${carbWord}`, goals.protein && `${one(goals.protein)} g protein`, goals.fat && `${one(goals.fat)} g fat`].filter(Boolean).join(' · ') : 'None set.'}
          {'  '}<button type="button" style={linkBtn} onClick={() => setGoalsOpen(true)}>Change goals</button>
        </div>
      )}
      {goalsOpen && (
        <div>
          {(kit.questions || []).map((q) => (
            <label key={q.id} style={{ ...small, display: 'block', marginBottom: '8px' }}>{q.text}
              <input type="text" inputMode={q.id === 'diet' ? 'text' : 'decimal'} value={answers[q.id] || ''} aria-label={q.label ? `${q.label} goal` : 'Way of eating'}
                onChange={(e) => setAnswers({ ...answers, [q.id]: e.target.value })} style={{ ...field, display: 'block', width: '100%', boxSizing: 'border-box', marginTop: '3px' }} />
            </label>
          ))}
          {/* Net carbs: ticked by itself for keto and low carb until the person says otherwise. */}
          <label style={{ ...small, display: 'flex', alignItems: 'center', gap: '8px', marginBottom: '10px', cursor: 'pointer' }}>
            <input type="checkbox" style={{ width: 'auto', margin: 0 }}
              checked={answers.net ? answers.net === 'yes' : /keto|low[ -]?carb|atkins|carnivore/i.test(answers.diet || '')}
              onChange={(e) => setAnswers({ ...answers, net: e.target.checked ? 'yes' : 'no' })} />
            Count net carbs: carbs with the fiber taken off, the usual count on keto
          </label>
          <button type="button" style={btn} onClick={() => { saveGoals(answers); setGoalsOpen(false); }}>Save goals</button>
        </div>
      )}

      <div style={sec}>My foods</div>
      <div style={small}>
        When you type your own numbers for a food, pick another food for it, or pick a product online, that is kept and used the next time you log it.{' '}
        <button type="button" style={linkBtn} aria-expanded={!!myFoods} onClick={openMyFoods}>{myFoods ? 'Hide the list' : 'Show what is kept'}</button>
      </div>
      {myFoods && myFoods.length === 0 && <div style={{ ...small, marginTop: '6px' }}>Nothing is kept yet. Every food is counted from the food table.</div>}
      {(myFoods || []).map((f) => (
        <div key={f.id} style={{ display: 'flex', justifyContent: 'space-between', gap: '10px', borderBottom: '1px solid #2b2d3a', padding: '6px 2px', fontSize: '0.85rem' }}>
          <span style={{ overflowWrap: 'anywhere' }}>
            {f.food}
            <span style={{ ...small, display: 'block' }}>
              {f.label ? `${f.label.replace(/^Open Food Facts:\s*/, 'Looked up online: ')}, ${whole(f.numbers.kcal)} kcal in 100 g`
                : f.fdc_id ? 'Another food from the table, picked by you'
                : `Your numbers for ${f.amount || 'one serving'}: ${whole(f.numbers.kcal)} kcal, ${one(f.numbers.carbs)} g carbs`}
            </span>
          </span>
          <button type="button" style={{ ...linkBtn, color: '#ff5555', whiteSpace: 'nowrap' }} aria-label={`Forget what is kept for ${f.food}`} onClick={() => forgetFood(f)}>Forget</button>
        </div>
      ))}

      <div style={sec}>Packaged foods</div>
      <label style={{ display: 'flex', alignItems: 'center', gap: '8px', fontSize: '0.9rem', cursor: 'pointer' }}>
        <input type="checkbox" style={{ width: 'auto', margin: 0 }} checked={!!goals.online} onChange={(ev) => saveGoals({ ...answers, online: ev.target.checked ? 'yes' : 'no' })} />
        Look up packaged foods online
      </label>
      <div style={{ ...small, marginTop: '6px' }}>
        Off, the food log sends nothing off this device. On, a food the table inside the app does not know, a brand for example, is looked up
        at Open Food Facts, a free public database kept by a non-profit. A lookup sends the food's name or its barcode number and, as every
        internet request does, your internet address. It sends nothing else: no account, no name, nothing else from your log. Nothing is sent
        at any other time. What you look up can say something about you, a way of eating or a health condition for example, which is why this
        stays off until you check it. If you would rather they not see your internet address, turn on a VPN first. Volunteers type those numbers in and
        some are wrong, so compare a looked-up food with the label on its package. On a phone, turning this on also adds "Scan a barcode"
        under the box at the top: the camera's picture is read inside Zynkbot and only the number under the barcode is looked up.
      </div>
      {goals.online && <div style={{ ...small, marginTop: '4px' }}>Packaged food numbers come from Open Food Facts, under the Open Database License.</div>}

      {progressOpen && <DietProgress userId={userId} notify={notify} onClose={() => setProgressOpen(false)} onOpenDay={(d) => { setDay(d); setProgressOpen(false); }} />}
      {!kitchenOn && <div style={{ ...small, marginTop: '18px', borderTop: '1px solid #2b2d3a', paddingTop: '10px' }}>Better together: with the Kitchen kit on, "What can I make tonight?" suggests dinners that fit what is left of your day.</div>}
    </ControlsPage>
  );
}
