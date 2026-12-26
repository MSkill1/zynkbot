import React, { useEffect, useState, useCallback } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import ControlsPage from './ControlsPage';
import { KitVoiceButton } from './VoiceCommands';
import OwnModelNote, { KITCHEN_NOTE } from './OwnModelNote';
import KitMic, { withSaid } from './KitMic';
import { localDay } from './GroceryListModal';
import { confirmDialog } from '../utils/confirmDialog';
import { usedBy, usedAsked, markUsedAsked, madeLately, sameDish } from '../utils/kitchenUsed';
import { weekPlanOn } from '../utils/weekPlan';
import { MEAL_PREP_ASK, prepFor, prepAsked, markPrepAsked } from '../utils/mealPrep';

const splitList = (v) => String(v || '').split(',').map((x) => x.trim()).filter(Boolean);
const key = (name) => String(name || '').trim().toLowerCase();
/** The freezer's entries carry a count (freezer.rs, 2026-12-08): "chili ×3" is chili, three. */
export const parseEntry = (e) => { const m = /^(.+?)\s*[×x]\s*(\d+)\s*$/i.exec(String(e || '').trim()); return m ? { name: m[1].trim(), count: Math.max(1, Number(m[2])) } : { name: String(e || '').trim(), count: 1 }; };
const entryOf = (name, count) => `${name} ×${Math.max(1, count)}`;
/** "hamburger (1 lb)" is hamburger on the Grocery list. */
const baseName = (name) => String(name || '').replace(/\s*\([^)]*\)\s*$/, '').trim();
/** What was typed into the freezer's box: "3 chilis", "chili x3" or just "chili". */
export const typedCount = (text) => {
  const t = String(text || '').trim();
  let m = /^(\d+)\s*[×x]?\s+(.+)$/.exec(t); if (m) return { name: m[2].trim(), count: Math.max(1, Number(m[1])) };
  m = /^(.+?)\s*[×x]\s*(\d+)$/i.exec(t); if (m) return { name: m[1].trim(), count: Math.max(1, Number(m[2])) };
  return { name: t, count: 1 };
};
/** The words that carry a name, plurals as one word: "Hearty Lentil Soup" and "lentil soups" share two. */
const SMALL_WORDS = ['the', 'and', 'with', 'for', 'from', 'recipe', 'style'];
const stem = (w) => {
  let s = w;
  if (!s.endsWith('ss') && s.endsWith('s') && s.length > 3) s = s.slice(0, -1);
  if (s.endsWith('e') && s.length > 3) s = s.slice(0, -1);
  return s;
};
const nameWords = (name) => [...new Set(String(name || '').toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length >= 3 && !SMALL_WORDS.includes(w)).map(stem))];
/** The saved recipe for a dish: the one of the same name, else the only one whose name holds
 *  every word of the dish's, or the other way round ("lentil soup" has "Hearty Lentil Soup"). */
export const recipeFor = (recipes, dish) => {
  const all = recipes || [];
  const same = all.find((r) => key(r.name) === key(dish));
  if (same) return same;
  const d = nameWords(dish);
  if (!d.length) return null;
  const fits = all.filter((r) => { const w = nameWords(r.name); return w.length > 0 && (d.every((x) => w.includes(x)) || w.every((x) => d.includes(x))); });
  return fits.length === 1 ? fits[0] : null;
};
/** Does a dish have leftovers on `today` (YYYY-MM-DD)? The same rule as meals.rs. */
export const leftoversOn = (m, today) => m.until === 'keep' || (!!m.until && m.until >= today);
/**
 * Does a dish stay under Meals you made? (Matt, 2026-12-20: "Why would we save meals that I'm
 * never going to make again?") It stays while it has leftovers, while it is new enough to be
 * asked about (made today or yesterday), while its saved recipe is kept (not answered No), and
 * while it carries a note from before notes moved into recipes. Any other dish the window
 * takes off the list: a dish that was only typed is gone when its leftovers are.
 */
export const mealStays = (m, recipes, today) => leftoversOn(m, today) || madeLately(m.made, today) || !!m.note
  || (m.verdict !== 'no' && !!recipeFor(recipes, m.name));
/** How long a bought grocery item counts as in the kitchen; the same number as kits.rs. */
const PANTRY_DAYS = 14;

/**
 * The Kitchen kit's window: one list of everything in the kitchen, and the way things get
 * onto the Grocery list (Matt, 2026-12-06; before that a checked box meant "I have it",
 * unchecking meant "gone for good", and a separate "Out" section had ticks of its own, so
 * a tick meant something different in each kit's window).
 *
 * - A checked box means "out, on the Grocery list"; unchecked means "I have it". Checking
 *   puts the item on the Grocery list; unchecking takes it off again, which is also how a
 *   mistaken check is undone and how "I had it after all" is said.
 * - The ✕ removes an item from the kitchen for good (and from the Grocery list if it is on it).
 * - The tick lists given when the kit went on (cupboard, fridge, freezer, spice rack) are
 *   the kit's answers (kit_kitchen_answers, which sync). "From the Grocery list" holds what
 *   those lists do not name: things bought in the last two weeks, and things on the list now
 *   (something new added by voice shows there checked until "Done shopping" unchecks it).
 * - An item in the Grocery list's cart is still out, so it stays checked until Done shopping.
 * - The lists are laid out in columns (he had fifty rows to scroll).
 * - "Meals you made" (Matt, 2026-12-06): a dish is typed in once, or entered by "I made it"
 *   under a recipe. Until 2026-12-20 the top of the window asked "How did it go?" with Good,
 *   OK and Not again, then for a note. Matt that day: "the not again should be save this to
 *   your recipes, and you say no. If you do like the recipe, you can save it either as you
 *   liked it the way it was or with a note on what to do differently." So the newest dish
 *   that has a saved recipe is asked once, "Save this to your recipes?": Save as it was,
 *   Save with a note (the note becomes the recipe's last line), or No, which then asks
 *   "Remove its recipe too?". A dish that was only typed has no recipe and is not asked
 *   ("why are you trying to create a recipe ... that has no recipe?"). A dish stays in the
 *   section while `mealStays` says so; Zynkbot is told the leftovers only (meals.rs).
 * - Every section folds (Matt, 2026-12-06, on his phone: the dishes were "at the very bottom
 *   after all these lists", and a note he typed had "no way to save"). "Meals you made" is
 *   first and open; the lists start closed, each heading saying how many things it holds
 *   and how many are on the Grocery list; what was opened is remembered on the device.
 * - "Recipes" (Matt, 2026-12-09: "we need a recipe section for the kitchen"): the names; a
 *   tap opens the text as it was saved; Change edits the name and the text; Remove asks
 *   first; "Add a recipe" takes one pasted or typed. A reply is saved from the conversation
 *   with the Save recipe button under it (RecipeButtons.jsx). A dish under "Meals you made"
 *   that has a recipe shows a "Recipe" link that opens it in place.
 * - "Still there?" (Matt, 2026-12-18; built 2026-12-23): the fridge's things after a week and
 *   the freezer's after three months are asked about once, in a box at the top: Yes or Gone.
 *   Until a thing is answered for, "What can I make tonight?" and Meal prep propose nothing
 *   from it. A checkbox under the lists turns the asking off (kitchen_since.rs).
 * - Since 2026-12-20 the window is where the kitchen is changed (Matt: "It's not wrong to
 *   expect users, if they want to use the kitchen app or the snap-in, to open the snap-in").
 *   Until then the app also read sentences for the lists, the freezer, the leftovers and
 *   the recipes. "We're out of eggs" is the one that stays, with the Grocery list.
 *
 * Props: kit (from list_kits), userId, onClose, onAsk(text), onChanged, notify.
 */
export default function KitchenModal({ kit, userId, onClose, onAsk, onChanged, notify, startOpen, onSomethingElse, ownModel }) {
  const [answers, setAnswers] = useState(kit.answers || {});
  useEffect(() => { setAnswers(kit.answers || {}); }, [kit.answers]);
  // The lists as they are now, not as the page last loaded them: something said by voice with
  // the window closed changed them without the page hearing of it (KI-134, 2026-12-08).
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { onChanged?.(); }, []);
  const [grocery, setGrocery] = useState(null);
  const [adding, setAdding] = useState({});   // question id -> what is being typed
  const [more, setMore] = useState({});       // question id -> the usual items are shown

  const lists = (kit.questions || []).filter((q) => (q.options || []).length > 0);
  const ask = (kit.prompts || []).find((p) => p.action === 'open_kitchen')?.text || 'What can I make tonight from what I have?';

  const loadGrocery = useCallback(async () => {
    try { setGrocery(await invoke('kit_items', { kitId: 'grocery', userId })); } catch (_) { setGrocery([]); }
  }, [userId]);
  useEffect(() => { loadGrocery(); }, [loadGrocery]);
  // "Still there?" (Matt, 2026-12-18; kitchen_since.rs): every thing in the fridge and the
  // freezer carries the day it came in, and one that has been there a week (the fridge) or
  // three months (the freezer) is asked about once, in a box at the top. `on` is the switch
  // under the lists; `old` the things to ask about, each { list, name, entry, since, days }.
  const [since, setSince] = useState({ on: true, old: [] });
  const loadSince = useCallback(async () => {
    try { const r = await invoke('kitchen_since', { userId }); setSince({ on: r?.on !== false, old: Array.isArray(r?.old) ? r.old : [] }); }
    catch (_) { setSince({ on: true, old: [] }); }
  }, [userId]);
  useEffect(() => { loadSince(); }, [loadSince]);
  useEffect(() => {
    const uns = [];
    listen('kit-items-changed', () => { loadGrocery(); loadSince(); }).then((u) => uns.push(u));
    listen('zynksync-memories-updated', () => { loadGrocery(); loadSince(); }).then((u) => uns.push(u));
    return () => { uns.forEach((u) => u()); };
  }, [loadGrocery, loadSince]);

  // Meals you made: newest first. `saving` is the dish whose recipe question is past its first
  // tap: { id, step: 'note', note } while a note is typed, { id, name, step: 'remove' } while
  // "Remove its recipe too?" stands after a No. That step keeps the name: a dish answered No
  // with no leftovers left is off the list at once, and the question still stands.
  const [meals, setMeals] = useState(null);
  const [mealName, setMealName] = useState('');
  const [saving, setSaving] = useState(null);
  // Which sections are open. Every one is closed each time the Kitchen is opened (Matt,
  // 2026-12-08: "When you open any of the kits, all of the drop-downs should be closed");
  // until then Meals and This week began open and the rest were remembered on the device.
  // `startOpen` is for the tests, most of which work inside a section.
  const [open, setOpen] = useState(() => ({ ...(startOpen || {}) }));
  const toggle = (id) => setOpen((o) => ({ ...o, [id]: !o[id] }));
  // Recipes (recipes.rs, 2026-12-09): `shown` is the one whose text is open; `form` is what is
  // being typed in "Add a recipe" or "Change" ({ id, name, text }; id null for a new one);
  // `seen` is the dish under Meals you made whose recipe is open.
  const [recipes, setRecipes] = useState(null);
  const [shown, setShown] = useState(null);
  const [form, setForm] = useState(null);
  const [seen, setSeen] = useState(null);
  // Meal prep (utils/mealPrep.js, 2026-12-18): the dishes picked for a large batch and not yet
  // answered for, and the number of portions being chosen for the freezer.
  const [preps, setPreps] = useState([]);
  const [prepN, setPrepN] = useState(null);
  const loadMeals = useCallback(async () => {
    let ms = null;
    let rs = null;
    try { ms = await invoke('kitchen_meals', { userId }); } catch (_) { ms = null; }
    // The week of dinners is set aside for 1.0 (utils/weekPlan.js): not read while it is.
    if (weekPlanOn()) { try { setWeek(await invoke('kitchen_week', { userId })); } catch (_) { setWeek([]); } } else setWeek([]);
    try { setPreps((await invoke('kitchen_prep', { userId })) || []); } catch (_) { setPreps([]); }
    try { rs = await invoke('kitchen_recipes', { userId }); } catch (_) { rs = null; }
    // Two things are put in order here, and only when both lists were read: a list that
    // failed to load must not look like "this dish has no recipe".
    if (ms && rs) {
      // A note from before notes moved into recipes (2026-12-20) goes to the dish's recipe
      // as its last line, once the dish has a recipe. Until then it stays with the dish.
      for (const m of ms.filter((x) => x.note && recipeFor(rs, x.name))) {
        try {
          const r = await invoke('kitchen_recipe_note', { memoryId: recipeFor(rs, m.name).id, note: m.note });
          await invoke('kitchen_meal_set', { memoryId: m.id, verdict: null, note: '' });
          rs = rs.map((x) => (r && x.id === r.id ? r : x));
          ms = ms.map((x) => (x.id === m.id ? { ...x, note: '' } : x));
        } catch (_) { /* tried again the next time the list is read */ }
      }
      // A dish that is not kept leaves the list when its leftovers are gone (`mealStays`).
      const today = localDay();
      const gone = ms.filter((m) => !mealStays(m, rs, today));
      for (const m of gone) { try { await invoke('kitchen_meal_forget', { memoryId: m.id }); } catch (_) { /* gone already */ } }
      if (gone.length) ms = ms.filter((m) => !gone.some((g) => g.id === m.id));
    }
    setMeals(ms || []);
    setRecipes(rs || []);
  }, [userId]);
  // This week: a dinner planned for each of the coming days (meals.rs, 2026-12-07). `week`
  // holds the planned days; `dishes` what is being typed on a day, by its date.
  const [week, setWeek] = useState(null);
  const [dishes, setDishes] = useState({});
  const DAYS = 8;   // today and the week ahead
  const days = Array.from({ length: DAYS }, (_, i) => { const d = new Date(); d.setDate(d.getDate() + i); return d; });
  const dayKey = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const dayLabel = (d, i) => (i === 0 ? 'Today' : i === 1 ? 'Tomorrow' : d.toLocaleDateString(undefined, { weekday: 'long' })) + d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' }).replace(/^/, ', ');
  const planned = (d) => (week || []).find((p) => p.day === dayKey(d));
  const dishOf = (d) => (dishes[dayKey(d)] !== undefined ? dishes[dayKey(d)] : (planned(d)?.dish || ''));
  const savePlan = async (d) => {
    const typed = dishes[dayKey(d)];
    if (typed === undefined) return;
    const dish = typed.trim();
    const was = planned(d);
    if (dish === (was?.dish || '')) { setDishes((x) => { const n = { ...x }; delete n[dayKey(d)]; return n; }); return; }
    const ok = dish ? await meal('save that', () => invoke('kitchen_plan_set', { userId, day: dayKey(d), dish }))
      : (was ? await meal('clear that', () => invoke('kitchen_plan_clear', { memoryId: was.id })) : true);
    if (ok) setDishes((x) => { const n = { ...x }; delete n[dayKey(d)]; return n; });
  };
  const planText = 'Plan my dinners for the next seven days from what I have and the meals I have made.';
  useEffect(() => { loadMeals(); }, [loadMeals]);
  useEffect(() => {
    const uns = [];
    listen('zynksync-memories-updated', () => loadMeals()).then((u) => uns.push(u));
    // The kitchen changed from the conversation while the window is open: "we're out of
    // chili" takes it out of the freezer, I made it adds a dish (KI-134).
    listen('kit-items-changed', () => loadMeals()).then((u) => uns.push(u));
    return () => { uns.forEach((u) => u()); };
  }, [loadMeals]);
  const meal = async (what, call) => {
    try { await call(); await loadMeals(); return true; }
    catch (e) { notify?.(`Could not ${what}: ${e}`); return false; }
  };
  const addMeal = async () => {
    const name = mealName.trim();
    if (!name) return;
    if (await meal('add that', () => invoke('kitchen_meal_add', { userId, name }))) setMealName('');
  };
  // "Save this to your recipes?" The recipe is saved already: "I made it" keeps it at once,
  // and a dish typed in is asked only when a recipe of its name is saved. So "as it was"
  // records the answer, a note becomes the recipe's last line, and No asks whether the
  // recipe goes too.
  const answerRecipe = (m, verdict) => meal('save that', () => invoke('kitchen_meal_set', { memoryId: m.id, verdict, note: null }));
  const saveWithNote = async (m) => {
    const note = (saving?.note || '').trim();
    const r = recipeFor(recipes, m.name);
    try {
      if (note && r) await invoke('kitchen_recipe_note', { memoryId: r.id, note });
      await invoke('kitchen_meal_set', { memoryId: m.id, verdict: 'kept', note: null });
    } catch (e) { notify?.(`Could not save that: ${e}`); return; }
    setSaving(null);
    await loadMeals();
  };
  // The next question is put up at the tap, before the answer is stored: the dish may leave
  // the list with that answer, and the box must not go away and come back.
  const sayNo = async (m) => {
    setSaving({ id: m.id, name: m.name, step: 'remove' });
    if (!(await answerRecipe(m, 'no'))) setSaving(null);
  };
  const removeItsRecipe = async (m) => {
    const r = recipeFor(recipes, m.name);
    if (r && !(await meal('remove that', () => invoke('kitchen_recipe_forget', { memoryId: r.id })))) return;
    setSaving(null);
  };
  const formReady = !!form && !!form.name.trim() && !!form.text.trim();
  const saveRecipe = async () => {
    if (!formReady) return;
    const name = form.name.trim();
    const text = form.text.trim();
    try {
      if (form.id == null) {
        const added = await invoke('kitchen_recipe_add', { userId, name, text });
        if (added?.note) notify?.(added.note);
        setShown(added?.recipe?.id ?? null);
      } else {
        await invoke('kitchen_recipe_set', { memoryId: form.id, name, text });
        setShown(form.id);
      }
      setForm(null);
      await loadMeals();
    } catch (e) { notify?.(`Could not save that: ${e}`); }
  };
  const removeRecipe = async (r) => {
    if (!(await confirmDialog(`Remove the recipe "${r.name}"? Its text is deleted for good.`))) return;
    if (await meal('remove that', () => invoke('kitchen_recipe_forget', { memoryId: r.id }))) { setShown(null); setForm(null); }
  };
  // The box at the top of the window is about one dish. "Save this to your recipes?" is asked
  // once of a dish that has a saved recipe, and not at all of a dish that was only typed.
  // What a making used up, and how many portions of it went in the freezer, are asked each
  // time the dish is made (`asking`, below, with those two questions).
  const latest = (meals || [])[0] || null;
  const savingDish = saving
    ? (meals || []).find((m) => m.id === saving.id) || (saving.step === 'remove' ? { id: saving.id, name: saving.name } : null)
    : null;

  const save = async (next) => {
    setAnswers(next);
    try { await invoke('set_kit_enabled', { kitId: kit.id, enabled: true, answers: next }); onChanged?.(); }
    catch (e) { notify?.(`Could not save: ${e}`); }
    loadSince();
  };
  // Usual items keep the list's order; the user's own items follow them.
  const withItem = (ans, q, name, on) => {
    const cur = splitList(ans[q.id]).filter((x) => x !== name);
    if (on) cur.push(name);
    const next = [...q.options.filter((o) => cur.includes(o)), ...cur.filter((x) => !q.options.includes(x))];
    return { ...ans, [q.id]: next.join(', ') };
  };
  const setItem = (q, name, on) => save(withItem(answers, q, name, on));
  // The freezer's entries keep a count; the usual items first, the user's own after them.
  const counted = (q) => q.id === 'freezer';
  const countOf = (q, name) => { const e = splitList(answers[q.id]).map(parseEntry).find((x) => key(x.name) === key(name)); return e ? e.count : 0; };
  const withCount = (ans, q, name, n) => {
    const cur = splitList(ans[q.id]);
    const i = cur.findIndex((e) => key(parseEntry(e).name) === key(name));
    const next = i >= 0 ? cur.map((e, j) => (j === i ? entryOf(name, n) : e)).filter((_, j) => j !== i || n > 0) : (n > 0 ? [...cur, entryOf(name, n)] : cur);
    const nameOf = (e) => parseEntry(e).name;
    const usual = q.options.map((o) => next.find((e) => nameOf(e) === o)).filter(Boolean);
    return { ...ans, [q.id]: [...usual, ...next.filter((e) => !q.options.includes(nameOf(e)))].join(', ') };
  };
  const setCount = (q, name, n) => save(withCount(answers, q, name, n));
  const add = (q) => {
    const typed = (adding[q.id] || '').trim();
    if (!typed) return;
    setAdding({ ...adding, [q.id]: '' });
    if (counted(q)) {
      const { name, count } = typedCount(typed);
      const usual = q.options.find((o) => o.toLowerCase() === name.toLowerCase());
      setCount(q, usual || name, countOf(q, usual || name) + count);
      return;
    }
    const usual = q.options.find((o) => o.toLowerCase() === typed.toLowerCase());
    setItem(q, usual || typed, true);
  };

  // The Grocery list's rows by name. "On the list" is needed, in the cart or not.
  const byName = new Map((grocery || []).map((i) => [key(i.name), i]));
  const onList = (name) => byName.get(key(baseName(name)))?.state === 'needed';
  const run = async (what, name, call) => {
    try { await call(); await loadGrocery(); }
    catch (e) { notify?.(`Could not ${what} ${name}: ${e}`); }
    loadSince();
  };
  // Checked: on the Grocery list (an existing row keeps its section and history).
  // `left`, when given, says whether some of it is still in the kitchen (the "What is left?" list).
  const need = (name, left = null) => run('add', name, () => invoke('kit_add_item', { kitId: 'grocery', userId, name: baseName(name), section: null, quantity: null, ...(left == null ? {} : { left }) }));
  // Unchecked, an item of the tick lists: off the Grocery list. A row that was never bought
  // was only this check, so it goes without a trace; one with a history is bought again.
  const haveListed = (name) => {
    const row = byName.get(key(baseName(name)));
    if (!row) return;
    run('change', name, () => (row.bought_count > 0
      ? invoke('kit_set_item_state', { memoryId: row.id, state: 'bought' })
      : invoke('kit_forget_item', { memoryId: row.id })));
  };
  // Unchecked, an item only the Grocery list knows: "I have it" is what keeps it in the kitchen.
  const haveRow = (row) => run('change', row.name, () => invoke('kit_set_item_state', { memoryId: row.id, state: 'bought' }));
  // ✕: out of the kitchen for good, and off the Grocery list if it is on it.
  const dropListed = async (q, name) => {
    const row = byName.get(key(baseName(name)));
    if (row && row.state === 'needed') await run('remove', name, () => invoke('kit_remove_item', { memoryId: row.id }));
    if (counted(q)) setCount(q, name, 0); else setItem(q, name, false);
  };
  const dropRow = (row) => run('remove', row.name, () => invoke('kit_remove_item', { memoryId: row.id }));

  const listed = new Set(lists.flatMap((q) => splitList(answers[q.id]).map((e) => key(baseName(parseEntry(e).name)))));
  const cutoff = localDay(new Date(Date.now() - PANTRY_DAYS * 86400000));
  const fromGrocery = (grocery || [])
    .filter((i) => !listed.has(key(i.name)))
    .filter((i) => i.state === 'needed' || (i.state === 'bought' && i.last_bought && i.last_bought >= cutoff))
    .sort((a, b) => a.name.localeCompare(b.name));
  const outCount = lists.reduce((n, q) => n + splitList(answers[q.id]).filter((e) => onList(parseEntry(e).name)).length, 0) + fromGrocery.filter((i) => i.state === 'needed').length;
  const count = lists.reduce((n, q) => n + splitList(answers[q.id]).length, 0) + fromGrocery.length - outCount;

  // "What is left?" after a dish is made: the things in the kitchen that the dish's name
  // names, in one list, before the recipe question. The spice rack is left out; a thing already
  // on the Grocery list counts as out. Until 2026-12-19 each thing was a question of its own,
  // "Did that use up your brisket?", with "Used one", "Used all of it" and "Some left". Matt
  // that day, after a chili made from the freezer's ground beef: "It didn't give me really an
  // option to say how much ground beef I had used", and then: "just bring up the counter for
  // how much is in their freezer. And let them deduct the amount", and have the things "come
  // up as a list of what's left", with what to put on the Grocery list. So: the freezer's own
  // counter for a thing that is counted, "Used up" for one that is not, "Buy more" for both.
  const [usedTick, setUsedTick] = useState(0);
  const [leftOf, setLeftOf] = useState({});
  const things = [
    ...lists.filter((q) => q.id !== 'spices').flatMap((q) => splitList(answers[q.id]).map(parseEntry)
      .filter((e) => !onList(e.name)).map((e) => ({ kind: 'shelf', q, name: e.name, count: e.count }))),
    ...fromGrocery.filter((i) => i.state === 'bought').map((row) => ({ kind: 'row', row, name: row.name })),
  ];
  // The newest dish, made today or yesterday: the list and the question below are put for
  // each making, whether or not the dish has had its recipe question. Until 2026-12-18 they
  // were put only for a dish not yet answered for, so a dish made a second time was never
  // asked about again.
  const fresh = !savingDish && latest && madeLately(latest.made, localDay()) ? latest : null;
  // Not listed: the freezer's entry that is this making's own portions. `frozen` is the app's
  // note with the dish (meals.rs), so a second device does not list it either.
  const itsOwnPortions = (th) => th.kind === 'shelf' && th.q.id === 'freezer' && fresh.frozen && sameDish(th.name, fresh.name);
  const usedList = fresh
    ? usedBy(fresh.name, things).filter((th) => !usedAsked(fresh.id, fresh.made, th.name) && !itsOwnPortions(th)) : [];
  const usedQ = usedList.length > 0;
  const isCounted = (th) => th.kind === 'shelf' && counted(th.q);
  const leftNow = (th) => { const a = leftOf[key(th.name)]; return a && a.left != null ? a.left : th.count; };
  const setLeft = (th, change) => setLeftOf((was) => ({ ...was, [key(th.name)]: { ...(was[key(th.name)] || {}), ...change } }));
  // "Done": the shelves are saved once, with every number and every "Used up" in them. A thing
  // to buy goes on the Grocery list as running low while some is left, and as out when none
  // is. One that is used up and to be bought again keeps its place on its shelf, as a thing
  // checked off in the lists below does: it counts as out until it is bought.
  const answerLeft = async () => {
    const said = usedList.map((th) => ({ th, a: leftOf[key(th.name)] || {} }));
    let next = answers;
    said.forEach(({ th, a }) => {
      markUsedAsked(asking.id, asking.made, th.name);
      if (isCounted(th)) { if (leftNow(th) !== th.count) next = withCount(next, th.q, th.name, leftNow(th)); }
      else if (th.kind === 'shelf' && a.gone && !a.buy) next = withItem(next, th.q, th.name, false);
    });
    if (next !== answers) await save(next);
    for (const { th, a } of said) {
      if (a.buy) await need(th.name, isCounted(th) ? leftNow(th) > 0 : !a.gone);
      else if (th.kind === 'row' && a.gone) await dropRow(th.row);
    }
    setLeftOf({});
    setUsedTick(usedTick + 1);
  };

  // "How many portions went in the freezer?" (Matt, 2026-12-18): asked once of a dish made
  // today or yesterday that was picked for a large batch (prep.rs keeps which), after what it
  // used up and before the recipe question. A number puts so many in the freezer's list under
  // the dish's name; "None" leaves the freezer alone. The leftovers in the fridge stay.
  const [, setPrepTick] = useState(0);
  const prepQ = fresh && !usedQ && !prepAsked(fresh.id, fresh.made) ? prepFor(fresh.name, preps) : null;
  // The dish the box is about: the one whose recipe question is being answered, or the newest
  // one while it has a question open. The recipe question is for a dish that has a saved
  // recipe and no answer yet.
  const recipeQ = latest && !latest.verdict && recipeFor(recipes, latest.name) ? latest : null;
  const asking = savingDish || (usedQ || prepQ ? fresh : recipeQ);
  const prepCount = prepN ?? 4;
  // A number puts so many in the freezer; "None" puts nothing in. Either way the app is told,
  // so the batch is answered for on every device and not only on this one.
  // The dishes are read again before the kitchen's lists are: the dish then says its portions
  // are frozen before the freezer's new entry is seen, and nothing is asked about that entry.
  const answerPrep = async (n) => {
    let now = '';
    try { now = await invoke('kitchen_prep_frozen', { userId, prepId: prepQ.id, memoryId: asking.id, count: n }); }
    catch (e) { notify?.(`Could not save that: ${e}`); return; }
    markPrepAsked(asking.id, asking.made);
    setPrepN(null);
    await loadMeals();
    if (n > 0) { notify?.(`In the freezer now: ${now}.`); onChanged?.(); }
    setPrepTick((t) => t + 1);
  };

  // Dinners Zynkbot suggested for a week that was asked for (meals.rs, 2026-12-18): each is
  // kept or dropped here, and only a kept one is a plan. The section opens by itself while
  // there are some, since choosing them is why the window was opened.
  const ideas = (week || []).filter((p) => p.suggested);
  const chosen = (week || []).filter((p) => !p.suggested);
  const weekHolds = [chosen.length ? `${chosen.length} planned` : '', ideas.length ? `${ideas.length} to choose from` : ''].filter(Boolean).join(', ') || 'nothing planned';
  const hadIdeas = ideas.length > 0;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { if (hadIdeas) setOpen((o) => (o.week ? o : { ...o, week: true })); }, [hadIdeas]);
  const keepIdea = (p) => meal('keep that', () => invoke('kitchen_plan_keep', { memoryId: p.id }));
  const keepAll = async () => { for (const p of ideas) { if (!(await keepIdea(p))) break; } };
  const dropIdeas = () => meal('clear those', () => invoke('kitchen_plan_drop_suggested', { userId }));
  const usesOf = (dish) => usedBy(dish, things).map((th) => th.name);

  // "Still there?": Yes keeps the thing, and it is not asked about again until it comes in
  // anew. Gone takes it off its list, as removing it from the lists below would; nothing goes
  // on the Grocery list for it. The switch under the lists stops the asking on every device.
  const stillThere = async (ones) => {
    try { await invoke('kitchen_still_there', { things: ones.map((t) => [t.list, t.name]) }); }
    catch (e) { notify?.(`Could not save that: ${e}`); }
    loadSince();
  };
  const goneNow = (t) => {
    const q = lists.find((l) => l.id === t.list);
    if (!q) return;
    if (counted(q)) setCount(q, t.name, 0); else setItem(q, t.name, false);
  };
  const switchSince = async (on) => {
    setSince((was) => ({ ...was, on }));
    try { await invoke('kitchen_since_switch', { on }); }
    catch (e) { notify?.(`Could not save that: ${e}`); }
    loadSince();
  };
  const sinceWords = (t) => {
    const d = new Date(`${t.since}T12:00:00`);
    const day = Number.isNaN(d.getTime()) ? t.since : d.toLocaleDateString(undefined, { day: 'numeric', month: 'long' });
    return `in the ${t.list} since ${day}`;
  };

  const sec = { color: '#bd93f9', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '14px 0 4px' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem' };
  // Two columns on a phone, three in the desktop window.
  const grid = { display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(150px, 1fr))', gap: '0 12px' };
  const cell = { display: 'flex', alignItems: 'center', gap: '8px', padding: '6px 2px', borderBottom: '1px solid #2b2d3a', fontSize: '0.92rem', minWidth: 0 };
  const box = { width: '20px', height: '20px', margin: 0, flexShrink: 0 };
  const x = { background: 'none', border: 'none', color: '#6272a4', cursor: 'pointer', fontSize: '0.9rem', padding: '0 2px', marginLeft: 'auto', flexShrink: 0 };
  const linkBtn = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.8rem', padding: 0, whiteSpace: 'nowrap' };
  const field = { flex: 1, minWidth: 0, background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '8px 10px', fontSize: '0.9rem' };
  const pill = (on, color, big) => ({ background: on ? color : '#44475a', color: on ? '#282a36' : '#f8f8f2', border: 'none', borderRadius: '8px', padding: big ? '10px 16px' : '5px 10px', fontSize: big ? '0.95rem' : '0.8rem', fontWeight: on || big ? 'bold' : 'normal', cursor: 'pointer' });
  // Leftovers (2026-12-07): a dish made in the last four days counts as food in the fridge; the
  // line under it says when that stops, and a tap offers ten more days, until told, or finished.
  const [keeping, setKeeping] = useState(null);
  const todayKey = localDay();
  const hasLeftovers = (m) => leftoversOn(m, todayKey);
  const leftoverWords = (m) => {
    if (m.until === 'keep') return 'kept until you say';
    const d = new Date(`${m.until}T12:00:00`);
    return Number.isNaN(d.getTime()) ? 'kept' : `clears ${d.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' })}`;
  };
  const keep = async (m, until) => { if (await meal('save that', () => invoke('kitchen_meal_keep', { memoryId: m.id, until }))) setKeeping(null); };
  // Froze it: so many portions into the freezer's list, and the leftovers in the fridge are done.
  const [freezing, setFreezing] = useState(null);   // { id, n } while the number is being chosen
  const freeze = async (m, n) => {
    if (await meal('save that', () => invoke('kitchen_freeze', { memoryId: m.id, count: n }))) { setKeeping(null); setFreezing(null); onChanged?.(); }
  };
  const stepBtn = { background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', width: '28px', height: '28px', fontSize: '1rem', lineHeight: 1, cursor: 'pointer', flexShrink: 0 };
  const stepper = (n, name, less, more) => (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: '4px', flexShrink: 0 }}>
      <button type="button" style={stepBtn} aria-label={`One ${name} less`} onClick={less}>−</button>
      <span aria-label={`${n} ${name}`} style={{ minWidth: '1.6em', textAlign: 'center', fontWeight: 'bold', fontSize: '0.92rem' }}>{n}</span>
      <button type="button" style={stepBtn} aria-label={`One ${name} more`} onClick={more}>+</button>
    </span>
  );
  const madeOn = (m) => {
    const d = new Date(`${m.made}T12:00:00`);
    const day = Number.isNaN(d.getTime()) ? m.made : d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
    return m.times > 1 ? `${day}, made ${m.times} times` : day;
  };
  const row = (id, name, checked, onToggle, onDrop) => (
    <div key={id} style={cell}>
      <label style={{ display: 'flex', alignItems: 'center', gap: '8px', cursor: 'pointer', minWidth: 0, flex: 1 }}>
        <input type="checkbox" checked={checked} onChange={onToggle} style={box} aria-label={checked ? `${name}, on the Grocery list` : `${name}, add to the Grocery list`} />
        <span style={{ overflowWrap: 'anywhere', color: checked ? '#ffb86c' : undefined }}>{name}</span>
      </label>
      <button type="button" style={x} title="Remove from your kitchen for good" aria-label={`Remove ${name} from your kitchen`} onClick={onDrop}><Icon name="close" /></button>
    </div>
  );

  // A section's heading: a button that opens and closes it, with what it holds at the right.
  const fold = (id, title, holds) => (
    <button type="button" aria-expanded={!!open[id]} onClick={() => toggle(id)}
      style={{ display: 'flex', alignItems: 'center', gap: '8px', width: '100%', background: '#343746', border: 'none', borderRadius: '8px', padding: '12px 10px', marginTop: '8px', cursor: 'pointer', textAlign: 'left' }}>
      <span aria-hidden="true" style={{ color: '#bd93f9', width: '14px', flexShrink: 0 }}>{open[id] ? '▾' : '▸'}</span>
      <span style={{ ...sec, margin: 0, fontSize: '0.8rem', fontWeight: 'bold' }}>{title}</span>
      {holds && <span style={{ ...small, marginLeft: 'auto', textAlign: 'right' }}>{holds}</span>}
    </button>
  );
  const holding = (n, out) => (n ? `${n}` : 'none') + (out ? `, ${out} on the Grocery list` : '');
  const body = { padding: '4px 4px 8px' };
  // A recipe's text, as it was saved: line breaks kept, nothing reworded.
  const recipeText = { whiteSpace: 'pre-wrap', overflowWrap: 'anywhere', background: '#282a36', border: '1px solid #44475a', borderRadius: '8px', padding: '10px', marginTop: '8px', fontSize: '0.9rem', lineHeight: 1.45 };
  const recipeForm = () => (
    <div role="group" aria-label={form.id == null ? 'A new recipe' : 'Change this recipe'} style={{ display: 'flex', flexDirection: 'column', gap: '8px', marginTop: '10px' }}>
      <input type="text" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Its name, for example: Lentil soup" aria-label="Name of the recipe" style={{ ...field, flex: 'none' }} />
      <textarea value={form.text} onChange={(e) => setForm({ ...form, text: e.target.value })} rows={10} placeholder="Paste or type the recipe: what goes in it, and how it is made." aria-label="The recipe"
        style={{ ...field, flex: 'none', resize: 'vertical', fontFamily: 'inherit', lineHeight: 1.45 }} />
      <div style={{ display: 'flex', gap: '12px', alignItems: 'center' }}>
        <button type="button" disabled={!formReady} onClick={saveRecipe} style={{ ...pill(true, '#50fa7b', true), opacity: formReady ? 1 : 0.5, cursor: formReady ? 'pointer' : 'default' }}>Save</button>
        <button type="button" style={linkBtn} onClick={() => setForm(null)}>Cancel</button>
      </div>
    </div>
  );

  return (
    <ControlsPage icon={kit.icon || '🍳'} tour="kitchen" title="Your kitchen" accent="#50fa7b" zIndex={1200} closeLabel="Close" onClose={onClose}
      subtitle={(count ? `${count} things in it` : 'Nothing in it yet') + (outCount ? `, ${outCount} on the Grocery list` : '')}
      introKey="kitchen_window"
      intro={<>This is everything Zynkbot believes is in your kitchen when you ask what you can make. <b>Check a box when you run out of something.</b> It goes on your Grocery list and counts as out. <b>Uncheck it</b> if you have it after all, and it comes off the Grocery list. When you buy it and tap "Done shopping" on the Grocery list, the box unchecks by itself. The ✕ removes an item from your kitchen for good. Something new you add to the Grocery list, by voice or by typing, shows here under "From the Grocery list", checked until it is bought. Things bought there stay in your kitchen for two weeks. Under <b>Recipes</b> are the recipes you kept: tap Save recipe under one Zynkbot gives you, or add your own.</>}>
      {ownModel && <OwnModelNote>{KITCHEN_NOTE}</OwnModelNote>}
      <KitVoiceButton section="Kitchen kit" />
      {asking && (
        <div role="group" aria-label={`About the ${asking.name}`} style={{ background: '#282a36', border: '1px solid #50fa7b', borderRadius: '10px', padding: '12px', marginBottom: '14px' }}>
          {usedQ ? (
            <>
              <div style={{ fontSize: '0.95rem', marginBottom: '4px' }}><b>You made {asking.name}.</b> What is left?</div>
              <div style={{ ...small, marginBottom: '8px' }}>Set what you have now. "Buy more" puts it on your Grocery list.</div>
              {usedList.map((th) => {
                const a = leftOf[key(th.name)] || {};
                return (
                  <div key={`${th.kind}:${th.name}`} role="group" aria-label={th.name} style={{ display: 'flex', alignItems: 'center', gap: '6px 12px', flexWrap: 'wrap', padding: '8px 0', borderTop: '1px solid #44475a' }}>
                    <span style={{ flex: '1 1 110px', minWidth: 0, fontSize: '0.92rem', overflowWrap: 'anywhere' }}>
                      {th.name}
                      {isCounted(th) && <span style={{ ...small, display: 'block' }}>in the freezer</span>}
                    </span>
                    {isCounted(th)
                      ? <span style={{ display: 'inline-flex', alignItems: 'center', gap: '4px', flexShrink: 0 }}>
                            <button type="button" style={stepBtn} aria-label={`One less ${th.name}`} onClick={() => setLeft(th, { left: Math.max(0, leftNow(th) - 1) })}>−</button>
                            <span aria-label={`${leftNow(th)} ${th.name} left`} style={{ minWidth: '1.6em', textAlign: 'center', fontWeight: 'bold', fontSize: '0.92rem' }}>{leftNow(th)}</span>
                            <button type="button" style={stepBtn} aria-label={`One more ${th.name}`} onClick={() => setLeft(th, { left: Math.min(th.count, leftNow(th) + 1) })}>+</button>
                        </span>
                      : <label style={{ display: 'inline-flex', alignItems: 'center', gap: '6px', fontSize: '0.88rem', cursor: 'pointer', flexShrink: 0 }}>
                          <input type="checkbox" style={box} checked={!!a.gone} onChange={(e) => setLeft(th, { gone: e.target.checked })} />
                          Used up
                        </label>}
                    <label style={{ display: 'inline-flex', alignItems: 'center', gap: '6px', fontSize: '0.88rem', cursor: 'pointer', flexShrink: 0 }}>
                      <input type="checkbox" style={box} checked={!!a.buy} onChange={(e) => setLeft(th, { buy: e.target.checked })} />
                      Buy more
                    </label>
                  </div>
                );
              })}
              <div style={{ marginTop: '8px' }}>
                <button type="button" style={pill(true, '#50fa7b', true)} onClick={answerLeft}>Done</button>
              </div>
            </>
          ) : prepQ ? (
            <>
              <div style={{ fontSize: '0.95rem', marginBottom: '10px' }}><b>You made {asking.name}.</b> How many portions went in the freezer?</div>
              <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap' }}>
                {stepper(prepCount, 'portion', () => setPrepN(Math.max(1, prepCount - 1)), () => setPrepN(prepCount + 1))}
                <button type="button" style={pill(true, '#8be9fd', true)} onClick={() => answerPrep(prepCount)}>Into the freezer</button>
                <button type="button" style={pill(false, '#44475a', true)} onClick={() => answerPrep(0)}>None</button>
              </div>
            </>
          ) : !savingDish ? (
            <>
              <div style={{ fontSize: '0.95rem', marginBottom: '10px' }}><b>You made {asking.name}.</b> Save this to your recipes?</div>
              <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
                <button type="button" style={pill(true, '#50fa7b', true)} onClick={() => answerRecipe(asking, 'kept')}>Save as it was</button>
                <button type="button" style={pill(true, '#8be9fd', true)} onClick={() => setSaving({ id: asking.id, step: 'note', note: '' })}>Save with a note</button>
                <button type="button" style={pill(false, '#44475a', true)} onClick={() => sayNo(asking)}>No</button>
              </div>
            </>
          ) : saving.step === 'note' ? (
            <>
              <div style={{ fontSize: '0.95rem', marginBottom: '10px' }}><b>{asking.name}.</b> What would you do differently next time?</div>
              <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap' }}>
                <input type="text" value={saving.note} onChange={(e) => setSaving({ ...saving, note: e.target.value })} placeholder="For example: less paprika" aria-label={`Your note for the ${asking.name} recipe`}
                  onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); saveWithNote(asking); } }} style={field} />
                <button type="button" style={pill(true, '#50fa7b', true)} onClick={() => saveWithNote(asking)}>Save</button>
                <button type="button" style={linkBtn} onClick={() => setSaving(null)}>Back</button>
              </div>
              <div style={{ ...small, marginTop: '6px' }}>Your note becomes the last line of the recipe.</div>
            </>
          ) : (
            <>
              <div style={{ fontSize: '0.95rem', marginBottom: '10px' }}><b>{asking.name}</b> will not stay in this list. Remove its recipe too?</div>
              <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
                <button type="button" style={pill(false, '#44475a', true)} onClick={() => setSaving(null)}>Keep the recipe</button>
                <button type="button" style={pill(true, '#ff5555', true)} onClick={() => removeItsRecipe(asking)}>Remove the recipe</button>
              </div>
            </>
          )}
        </div>
      )}

      {/* "Still there?": until a thing here is answered for, the two buttons at the foot of the
          window propose nothing from it. */}
      {since.on && since.old.length > 0 && (
        <div role="group" aria-label="Still there?" style={{ background: '#282a36', border: '1px solid #ffb86c', borderRadius: '10px', padding: '12px', marginBottom: '14px' }}>
          <div style={{ fontSize: '0.95rem', marginBottom: '4px' }}><b>Still there?</b></div>
          <div style={{ ...small, marginBottom: '6px' }}>These have been in your kitchen for a while. Until you answer, no meal is suggested from them.</div>
          {since.old.map((t) => (
            <div key={`${t.list}:${t.name}`} data-testid={`still-${t.list}-${t.name}`} style={{ display: 'flex', alignItems: 'center', gap: '8px', padding: '6px 0', borderBottom: '1px solid #2b2d3a', flexWrap: 'wrap' }}>
              <span style={{ flex: 1, minWidth: '9em', overflowWrap: 'anywhere', fontSize: '0.92rem' }}>
                {t.entry}
                <span style={{ ...small, display: 'block' }}>{sinceWords(t)}</span>
              </span>
              <button type="button" style={pill(true, '#50fa7b', true)} aria-label={`${t.name} is still there`} onClick={() => stillThere([t])}>Yes</button>
              <button type="button" style={pill(false, '', true)} aria-label={`${t.name} is gone`} onClick={() => goneNow(t)}>Gone</button>
            </div>
          ))}
          {since.old.length > 1 && (
            <div style={{ marginTop: '10px' }}>
              <button type="button" style={linkBtn} onClick={() => stillThere(since.old)}>All still there</button>
            </div>
          )}
        </div>
      )}

      {/* This week, with Plan my week: set aside for 1.0 and kept (utils/weekPlan.js). Meal prep,
          at the foot of the window, is in its place. */}
      {weekPlanOn() && fold('week', 'This week', weekHolds)}
      {weekPlanOn() && open.week && (
        <div style={body}>
          <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap' }}>
            <button type="button" style={pill(true, '#50fa7b', true)} onClick={() => { onClose?.(); onAsk?.(planText); }}>Plan my week</button>
            <span style={small}>Zynkbot suggests dinners from what you have, and you keep the ones you want. Or type a dish on a day.</span>
          </div>
          {ideas.length > 0 && (
            <div role="group" aria-label="Suggested dinners" style={{ background: '#282a36', border: '1px solid #f1fa8c', borderRadius: '10px', padding: '10px 12px', margin: '10px 0' }}>
              <div style={{ fontSize: '0.92rem', marginBottom: '8px' }}><b>Zynkbot suggested {ideas.length === 1 ? 'a dinner' : `${ideas.length} dinners`}.</b> Keep the ones you want. Nothing is planned until you do.</div>
              <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
                <button type="button" style={pill(true, '#50fa7b', true)} onClick={keepAll}>Keep all</button>
                <button type="button" style={pill(false, '#44475a', true)} onClick={dropIdeas}>Clear the rest</button>
              </div>
            </div>
          )}
          {days.map((d, i) => {
            const p = planned(d);
            const uses = p ? usesOf(p.dish) : [];
            return (
              <div key={dayKey(d)} data-testid={`plan-${dayKey(d)}`} style={{ padding: '6px 2px', borderBottom: '1px solid #2b2d3a' }}>
              <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                <span style={{ width: '120px', flexShrink: 0, fontSize: '0.88rem', color: p ? '#f8f8f2' : '#9aa5c4' }}>{dayLabel(d, i)}</span>
                <input type="text" value={dishOf(d)} onChange={(e) => setDishes({ ...dishes, [dayKey(d)]: e.target.value })} onBlur={() => savePlan(d)} placeholder="Nothing planned"
                  aria-label={`Dinner on ${dayLabel(d, i)}`} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); e.target.blur(); } }} style={field} />
                {p && p.suggested && <button type="button" style={pill(true, '#f1fa8c', false)} aria-label={`Keep ${p.dish}`} title="Make this the dinner for the day" onClick={() => keepIdea(p)}>Keep</button>}
                {p && !p.suggested && <button type="button" style={pill(true, '#50fa7b', false)} aria-label={`Made ${p.dish}`} title="Move it to Meals you made" onClick={() => meal('save that', () => invoke('kitchen_plan_made', { userId, memoryId: p.id }))}>Made it</button>}
                {p && <button type="button" style={x} aria-label={`Clear ${dayLabel(d, i)}`} title="Clear this day" onClick={() => meal('clear that', () => invoke('kitchen_plan_clear', { memoryId: p.id }))}><Icon name="close" /></button>}
              </div>
              {p && (p.suggested || uses.length > 0) && (
                <div style={{ ...small, marginLeft: '128px', marginTop: '2px' }}>
                  {p.suggested ? 'Suggested, not planned yet. ' : ''}{uses.length > 0 ? `Uses your ${uses.join(' and ')}.` : ''}
                </div>
              )}
              </div>
            );
          })}
        </div>
      )}

      {fold('meals', 'Meals you made', (meals || []).length ? `${meals.length}` : 'none yet')}
      {open.meals && (
        <div style={body}>
          <div style={small}>Type a dish after you cook it. Its leftovers count as food for four days. A dish with a saved recipe stays in this list. The others leave it when their leftovers are gone.</div>
          <div style={{ display: 'flex', gap: '8px', alignItems: 'center', marginTop: '8px' }}>
            <input type="text" value={mealName} onChange={(e) => setMealName(e.target.value)} placeholder="What did you make?" aria-label="What did you make?"
              onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addMeal(); } }} style={field} />
            <KitMic onText={(t) => setMealName((x) => withSaid(x, t))} />
            <button type="button" onClick={addMeal} disabled={!mealName.trim()}
              style={{ background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '8px 12px', fontWeight: 'bold', cursor: 'pointer', opacity: mealName.trim() ? 1 : 0.5 }}>Add</button>
          </div>
          {(meals || []).map((m) => (
            <div key={m.id} data-testid={`meal-${m.id}`} style={{ padding: '10px 2px', borderBottom: '1px solid #2b2d3a' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' }}>
                <span style={{ fontWeight: 'bold', fontSize: '0.92rem', overflowWrap: 'anywhere' }}>{m.name}</span>
                <span style={small}>{madeOn(m)}</span>
                {/* Every dish has the line (Matt, 2026-12-08): one with no leftovers counted, an older
                    dish or one made before leftovers existed, says "Leftovers?" and the tap gives them. */}
                {(
                  <span style={{ display: 'inline-flex', gap: '6px', alignItems: 'center', flexWrap: 'wrap' }}>
                    {hasLeftovers(m) ? (
                      <button type="button" style={{ ...linkBtn, color: '#ffb86c' }} aria-expanded={keeping === m.id} aria-label={`Leftovers of ${m.name}: ${leftoverWords(m)}`}
                        title="Tap to keep them longer, say they are finished, or move them to the freezer" onClick={() => { setKeeping(keeping === m.id ? null : m.id); setFreezing(null); }}>
                        Leftovers, {leftoverWords(m)} ▾
                      </button>
                    ) : (
                      <button type="button" style={{ ...linkBtn, color: '#9aa5c4' }} aria-expanded={keeping === m.id} aria-label={`Leftovers of ${m.name}: none counted`}
                        title="Tap if there are leftovers of this dish" onClick={() => { setKeeping(keeping === m.id ? null : m.id); setFreezing(null); }}>
                        Leftovers? ▾
                      </button>
                    )}
                    {keeping === m.id && freezing?.id !== m.id && (
                      <>
                        {!hasLeftovers(m) && <button type="button" style={pill(false, '', false)} onClick={() => keep(m, '4')}>Keep 4 days</button>}
                        <button type="button" style={pill(false, '', false)} onClick={() => keep(m, '10')}>Keep 10 days</button>
                        <button type="button" style={pill(false, '', false)} onClick={() => keep(m, 'keep')}>Keep until I say</button>
                        {hasLeftovers(m) && <button type="button" style={pill(false, '', false)} onClick={() => keep(m, 'finished')}>Finished</button>}
                        <button type="button" style={pill(false, '', false)} onClick={() => setFreezing({ id: m.id, n: 1 })}>Froze it</button>
                      </>
                    )}
                    {keeping === m.id && freezing?.id === m.id && (
                      <>
                        <span style={small}>How many?</span>
                        {stepper(freezing.n, 'portion', () => setFreezing({ id: m.id, n: Math.max(1, freezing.n - 1) }), () => setFreezing({ id: m.id, n: freezing.n + 1 }))}
                        <button type="button" style={pill(true, '#8be9fd', false)} onClick={() => freeze(m, freezing.n)}>Into the freezer</button>
                      </>
                    )}
                  </span>
                )}
                {recipeFor(recipes, m.name) && (
                  <button type="button" style={linkBtn} aria-expanded={seen === m.id} aria-label={`Recipe for ${m.name}`} onClick={() => setSeen(seen === m.id ? null : m.id)}>Recipe {seen === m.id ? '▾' : '▸'}</button>
                )}
                <button type="button" style={x} title="Take this dish off the list for good" aria-label={`Forget ${m.name}`} onClick={() => meal('remove that', () => invoke('kitchen_meal_forget', { memoryId: m.id }))}><Icon name="close" /></button>
              </div>
              {seen === m.id && recipeFor(recipes, m.name) && <div style={{ ...recipeText, marginTop: '6px' }} data-testid={`meal-recipe-${m.id}`}>{recipeFor(recipes, m.name).text}</div>}
              {/* A note from before notes moved into recipes (2026-12-20): shown until the dish has a
                  recipe to hold it, which is when the window moves it there. */}
              {m.note && <div style={{ ...small, marginTop: '4px', overflowWrap: 'anywhere' }}>Your note: {m.note}</div>}
            </div>
          ))}
        </div>
      )}

      {fold('recipes', 'Recipes', (recipes || []).length ? `${recipes.length}` : 'none yet')}
      {open.recipes && (
        <div style={body}>
          <div style={small}>When Zynkbot gives you a recipe you want to keep, tap Save recipe under it. Or add your own here. Tap a name to read it.</div>
          {(recipes || []).map((r) => (
            <div key={r.id} data-testid={`recipe-${r.id}`} style={{ padding: '10px 2px', borderBottom: '1px solid #2b2d3a' }}>
              <button type="button" aria-expanded={shown === r.id} onClick={() => { setShown(shown === r.id ? null : r.id); if (form && form.id != null) setForm(null); }}
                style={{ ...linkBtn, color: '#f8f8f2', fontSize: '0.92rem', fontWeight: 'bold', whiteSpace: 'normal', textAlign: 'left', overflowWrap: 'anywhere' }}>
                <span aria-hidden="true" style={{ color: '#bd93f9' }}>{shown === r.id ? '▾' : '▸'}</span> {r.name}
              </button>
              {shown === r.id && form?.id !== r.id && (
                <>
                  <div style={recipeText}>{r.text}</div>
                  <div style={{ display: 'flex', gap: '8px', marginTop: '8px' }}>
                    <button type="button" style={pill(false, '', false)} aria-label={`Change ${r.name}`} title="Change its name or its text" onClick={() => setForm({ id: r.id, name: r.name, text: r.text })}>Change</button>
                    <button type="button" style={pill(false, '', false)} aria-label={`Remove ${r.name}`} title="Delete this recipe for good" onClick={() => removeRecipe(r)}>Remove</button>
                  </div>
                </>
              )}
              {form?.id === r.id && recipeForm()}
            </div>
          ))}
          {form && form.id == null ? recipeForm() : (
            <button type="button" style={{ ...pill(true, '#50fa7b', true), marginTop: '10px' }} onClick={() => { setForm({ id: null, name: '', text: '' }); setShown(null); }}>Add a recipe</button>
          )}
        </div>
      )}

      <div style={{ fontWeight: 'bold', fontSize: '0.95rem', marginTop: '16px' }}>Check to add to your Grocery list.</div>
      <div style={small}>Tap a section to open it. Uncheck if you have it after all. ✕ removes it from your kitchen for good.</div>

      {lists.map((q) => {
        const have = splitList(answers[q.id]);
        const names = counted(q) ? have.map((e) => parseEntry(e).name) : have;
        const rest = q.options.filter((o) => !names.includes(o));
        return (
          <div key={q.id}>
            {fold(q.id, q.label || q.text, holding(have.length, names.filter(onList).length))}
            {open[q.id] && (<div style={body}>
            {counted(q) && <div style={{ ...small, marginBottom: '4px' }}>Each thing has a count: − when one comes out, + when one goes in.</div>}
            <div style={counted(q) ? undefined : grid}>
              {counted(q)
                ? have.map((e) => { const { name, count } = parseEntry(e); return (
                  <div key={name} style={{ ...cell, gap: '10px' }}>
                    <label style={{ display: 'flex', alignItems: 'center', gap: '8px', cursor: 'pointer', minWidth: 0, flex: 1 }}>
                      <input type="checkbox" checked={onList(name)} onChange={() => (onList(name) ? haveListed(name) : need(name))} style={box} aria-label={onList(name) ? `${name}, on the Grocery list` : `${name}, add to the Grocery list`} />
                      <span style={{ overflowWrap: 'anywhere', color: onList(name) ? '#ffb86c' : undefined }}>{name}</span>
                    </label>
                    {stepper(count, name, () => setCount(q, name, count - 1), () => setCount(q, name, count + 1))}
                    <button type="button" style={{ ...x, marginLeft: 0 }} title="Remove from your freezer for good" aria-label={`Remove ${name} from your freezer`} onClick={() => dropListed(q, name)}><Icon name="close" /></button>
                  </div>); })
                : have.map((name) => row(name, name, onList(name), () => (onList(name) ? haveListed(name) : need(name)), () => dropListed(q, name)))}
            </div>
            <div style={{ display: 'flex', gap: '8px', alignItems: 'center', marginTop: '8px' }}>
              <input type="text" value={adding[q.id] || ''} onChange={(e) => setAdding({ ...adding, [q.id]: e.target.value })} placeholder={counted(q) ? 'Add something, "3 1-pound hamburger packs"…' : 'Add something…'} aria-label={`Add to ${q.label || q.text}`}
                onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); add(q); } }}
                style={{ flex: 1, minWidth: 0, background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '8px 10px', fontSize: '0.9rem' }} />
              <KitMic onText={(t) => setAdding((a) => ({ ...a, [q.id]: withSaid(a[q.id], t) }))} />
              <button type="button" onClick={() => add(q)} disabled={!(adding[q.id] || '').trim()}
                style={{ background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '8px 12px', fontWeight: 'bold', cursor: 'pointer', opacity: (adding[q.id] || '').trim() ? 1 : 0.5 }}>Add</button>
              {rest.length > 0 && (
                <button type="button" style={linkBtn} onClick={() => setMore({ ...more, [q.id]: !more[q.id] })}>
                  {more[q.id] ? 'Hide usual items' : `Usual items (${rest.length} more)`}
                </button>
              )}
            </div>
            {/* The usual items in their fixed order, each a button that adds it to the list above;
                one already there stays in its place, greyed, so nothing moves under the finger
                (Matt, 2026-12-04: the grid reshuffled when it held only the missing ones). */}
            {more[q.id] && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: '6px', marginTop: '8px' }}>
                {q.options.map((o) => {
                  const on = names.includes(o);
                  return (
                    <button key={o} type="button" disabled={on} onClick={() => (counted(q) ? setCount(q, o, 1) : setItem(q, o, true))}
                      style={{ background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '5px 10px', fontSize: '0.85rem', cursor: on ? 'default' : 'pointer', opacity: on ? 0.4 : 1 }}>
                      {on ? '✓' : '+'} {o}
                    </button>
                  );
                })}
              </div>
            )}
            </div>)}
          </div>
        );
      })}

      {fold('grocery', 'From the Grocery list', grocery === null ? '' : holding(fromGrocery.length, fromGrocery.filter((i) => i.state === 'needed').length))}
      {open.grocery && (
        <div style={body}>
          {grocery === null && <div style={small}>Loading…</div>}
          {grocery !== null && fromGrocery.length === 0 && <div style={small}>Nothing else bought in the last two weeks, and nothing else on the list.</div>}
          <div style={grid}>
            {fromGrocery.map((i) => row(i.id, i.name, i.state === 'needed', () => (i.state === 'needed' ? haveRow(i) : need(i.name)), () => dropRow(i)))}
          </div>
        </div>
      )}

      {/* The switch for "Still there?" (Matt, 2026-12-18: "We should be able to turn it off though"). */}
      <label style={{ display: 'flex', alignItems: 'center', gap: '8px', marginTop: '14px', fontSize: '0.88rem', cursor: 'pointer' }}>
        <input type="checkbox" style={box} checked={since.on} onChange={(e) => switchSince(e.target.checked)} aria-label="Ask whether old things are still there" />
        <span>Ask &quot;Still there?&quot; about things that have been in the fridge for a week or in the freezer for three months</span>
      </label>

      <button type="button" onClick={() => { onClose(); onAsk?.(ask); }}
        style={{ width: '100%', marginTop: '18px', padding: '14px', borderRadius: '10px', border: 'none', background: '#50fa7b', color: '#282a36', fontSize: '1rem', fontWeight: 'bold', cursor: 'pointer' }}>
        What can I make tonight?
      </button>
      {/* After a dinner was suggested in the conversation: the same "Something else" as under the reply. */}
      {onSomethingElse && (
        <button type="button" onClick={() => { onClose(); onSomethingElse(); }} title="Ask for a different dinner"
          style={{ width: '100%', marginTop: '10px', padding: '14px', borderRadius: '10px', border: '1px solid #50fa7b', background: 'transparent', color: '#50fa7b', fontSize: '1rem', fontWeight: 'bold', cursor: 'pointer' }}>
          Something else
        </button>
      )}
      {/* Meal prep (Matt, 2026-12-18): one dish cooked in a large batch, and most of it frozen. */}
      <button type="button" onClick={() => { onClose(); onAsk?.(MEAL_PREP_ASK); }} title="Ask for dishes worth cooking in a large batch"
        style={{ width: '100%', marginTop: '10px', padding: '14px', borderRadius: '10px', border: '1px solid #50fa7b', background: 'transparent', color: '#50fa7b', fontSize: '1rem', fontWeight: 'bold', cursor: 'pointer' }}>
        Meal prep
      </button>
      <div style={{ ...small, marginTop: '6px', textAlign: 'center' }}>
        Meal prep: Zynkbot suggests dishes worth cooking in a large batch from what you have. Say which one you want and you get its recipe. Freeze what you don't eat.
      </div>
    </ControlsPage>
  );
}
