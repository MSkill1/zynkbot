/* eslint-disable testing-library/no-node-access, testing-library/prefer-find-by */
import React, { useState } from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitchenModal, { recipeFor, mealStays } from './KitchenModal';
import { localDay } from './GroceryListModal';
import { setWeekPlanForTests } from '../utils/weekPlan';
import { MEAL_PREP_ASK } from '../utils/mealPrep';

// The Tauri bridge, as the app sees it: set_kit_enabled stores the answers, list_kits reads them back.
const store = { answers: {}, grocery: [], meals: [], week: [], recipes: [], preps: [], since: { on: true, old: [] }, kept: [] };
const inDays = (n) => { const d = new Date(); d.setDate(d.getDate() + n); return localDay(d); };
// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  if (cmd === 'set_kit_enabled') { store.answers = args.answers; return null; }
  if (cmd === 'kit_items') return store.grocery;
  if (cmd === 'kit_add_item') {
    const row = store.grocery.find((i) => i.name.toLowerCase() === args.name.toLowerCase());
    if (row) store.grocery = store.grocery.map((i) => (i === row ? { ...i, state: 'needed' } : i));
    else store.grocery = [...store.grocery, { id: 100 + store.grocery.length, name: args.name, state: 'needed', last_bought: null, bought_count: 0 }];
    return 1;
  }
  if (cmd === 'kit_forget_item') { store.grocery = store.grocery.filter((i) => i.id !== args.memoryId); return null; }
  if (cmd === 'kit_remove_item') { store.grocery = store.grocery.map((i) => (i.id === args.memoryId ? { ...i, state: 'removed' } : i)); return null; }
  if (cmd === 'kit_set_item_state') { store.grocery = store.grocery.map((i) => (i.id === args.memoryId ? { ...i, state: args.state, last_bought: localDay(), bought_count: (i.bought_count || 0) + (args.state === 'bought' ? 1 : 0) } : i)); return null; }
  if (cmd === 'kitchen_meals') return store.meals;
  if (cmd === 'kitchen_week') return store.week;
  if (cmd === 'kitchen_plan_set') { store.week = [...store.week.filter((p) => p.day !== args.day), { id: 700 + store.week.length, day: args.day, dish: args.dish }]; return store.week[store.week.length - 1]; }
  if (cmd === 'kitchen_plan_clear') { store.week = store.week.filter((p) => p.id !== args.memoryId); return null; }
  if (cmd === 'kitchen_plan_made') {
    const p = store.week.find((q) => q.id === args.memoryId); store.week = store.week.filter((q) => q !== p);
    const m = { id: 500 + store.meals.length, name: p.dish, made: localDay(), verdict: '', note: '', times: 1 }; store.meals = [m, ...store.meals]; return m;
  }
  if (cmd === 'kitchen_meal_add') { const m = { id: 500 + store.meals.length, name: args.name, made: localDay(), verdict: '', note: '', times: 1, until: inDays(4) }; store.meals = [m, ...store.meals]; return m; }
  if (cmd === 'kitchen_meal_set') {
    store.meals = store.meals.map((m) => (m.id === args.memoryId ? { ...m, verdict: args.verdict === null ? m.verdict : args.verdict, note: args.note === null ? m.note : args.note.trim() } : m));
    return store.meals.find((m) => m.id === args.memoryId);
  }
  if (cmd === 'kitchen_meal_forget') { store.meals = store.meals.filter((m) => m.id !== args.memoryId); return null; }
  if (cmd === 'kitchen_freeze') {
    const m = store.meals.find((x) => x.id === args.memoryId);
    store.meals = store.meals.map((x) => (x === m ? { ...x, until: '', frozen: true } : x));
    const cur = String(store.answers.freezer || '').split(',').map((e) => e.trim()).filter(Boolean);
    const i = cur.findIndex((e) => e.toLowerCase().startsWith(m.name.toLowerCase()));
    const n = (i >= 0 ? Number(/×(\d+)/.exec(cur[i])?.[1] || 1) : 0) + args.count;
    if (i >= 0) cur[i] = `${m.name} ×${n}`; else cur.push(`${m.name} ×${n}`);
    store.answers = { ...store.answers, freezer: cur.join(', ') };
    return store.meals.find((x) => x.id === args.memoryId);
  }
  // Meal prep: the dishes picked for a large batch, and the portions that went in the freezer.
  // The dish's leftovers in the fridge stay as they are.
  if (cmd === 'kitchen_prep') return store.preps;
  if (cmd === 'kitchen_prep_frozen') {
    const m = store.meals.find((x) => x.id === args.memoryId);
    store.preps = store.preps.filter((x) => x.id !== args.prepId);
    if (!args.count) return '';
    store.meals = store.meals.map((x) => (x === m ? { ...x, frozen: true } : x));
    const cur = String(store.answers.freezer || '').split(',').map((e) => e.trim()).filter(Boolean);
    const i = cur.findIndex((e) => e.toLowerCase().startsWith(m.name.toLowerCase()));
    const n = (i >= 0 ? Number(/×(\d+)/.exec(cur[i])?.[1] || 1) : 0) + args.count;
    if (i >= 0) cur[i] = `${m.name} ×${n}`; else cur.push(`${m.name} ×${n}`);
    store.answers = { ...store.answers, freezer: cur.join(', ') };
    return `${m.name} ×${n}`;
  }
  if (cmd === 'kitchen_meal_keep') {
    const until = args.until === 'finished' ? '' : args.until === 'keep' ? 'keep' : inDays(Number(args.until));
    store.meals = store.meals.map((m) => (m.id === args.memoryId ? { ...m, until } : m)); return store.meals.find((m) => m.id === args.memoryId);
  }
  if (cmd === 'kitchen_recipes') return store.recipes;
  if (cmd === 'kitchen_recipe_add') {
    const same = store.recipes.find((r) => r.text === args.text);
    if (same) return { recipe: same, note: `That recipe is already saved, as ${same.name}.` };
    const r = { id: 900 + store.recipes.length, name: args.name, text: args.text, saved: localDay() };
    store.recipes = [...store.recipes, r];
    return { recipe: r, note: null };
  }
  if (cmd === 'kitchen_recipe_set') { store.recipes = store.recipes.map((r) => (r.id === args.memoryId ? { ...r, name: args.name, text: args.text } : r)); return store.recipes.find((r) => r.id === args.memoryId); }
  if (cmd === 'kitchen_recipe_forget') { store.recipes = store.recipes.filter((r) => r.id !== args.memoryId); return null; }
  if (cmd === 'kitchen_recipe_note') {
    const said = args.note.trim();
    const line = `Note: ${said}${/[.!?]$/.test(said) ? '' : '.'}`;
    store.recipes = store.recipes.map((r) => (r.id === args.memoryId ? { ...r, text: `${r.text}\n\n${line}` } : r));
    return store.recipes.find((r) => r.id === args.memoryId);
  }
  // "Still there?" (kitchen_since.rs): the things to ask about are those of store.since.old that
  // are still on their list and were not answered Yes; the switch is store.since.on.
  if (cmd === 'kitchen_since') {
    const onList = (t) => String(store.answers[t.list] || '').split(',').map((e) => e.trim().replace(/\s*×\s*\d+$/, '')).includes(t.name);
    return { on: store.since.on, old: store.since.on ? store.since.old.filter((t) => onList(t) && !store.kept.includes(`${t.list}:${t.name}`)) : [] };
  }
  if (cmd === 'kitchen_still_there') { store.kept = [...store.kept, ...args.things.map(([list, name]) => `${list}:${name}`)]; return null; }
  if (cmd === 'kitchen_since_switch') { store.since = { ...store.since, on: args.on }; return null; }
  if (cmd === 'list_kits') return { kits: [{ ...baseKit, answers: store.answers }], future: [] };
  throw new Error('unexpected ' + cmd);
};
// Every section starts closed; most tests work inside them, so they start with every section open.
const ALL_OPEN = { week: true, meals: true, recipes: true, cupboard: true, freezer: true, grocery: true };
let startOpen = ALL_OPEN;
// Removing a recipe asks first; the answer is "yes" unless a test says otherwise.
const mockConfirm = jest.fn();
const notify = jest.fn();
beforeEach(() => {
  mockInvoke.mockImplementation(bridge); store.answers = {}; store.grocery = []; store.meals = []; store.week = []; store.recipes = []; store.preps = []; store.since = { on: true, old: [] }; store.kept = [];
  // The week of dinners is set aside for 1.0 (utils/weekPlan.js): off, as the app ships. The
  // tests of the code that is kept switch it on for themselves.
  setWeekPlanForTests(false);
  mockConfirm.mockResolvedValue(true);
  startOpen = ALL_OPEN;
});
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: (...a) => mockConfirm(...a) }));
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('./ControlsPage', () => ({ children, title, subtitle }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), R.createElement('div', null, subtitle), children);
});

const baseKit = {
  id: 'kitchen', name: 'Kitchen', icon: '🍳', enabled: true,
  questions: [
    { id: 'diet', text: 'Diet?' },
    { id: 'cupboard', text: 'Cupboard?', label: 'Cupboard', options: ['rice', 'flour', 'sugar', 'chocolate'] },
    { id: 'freezer', text: 'Freezer?', label: 'Freezer', options: ['frozen peas', 'pizza', 'fries'] },
  ],
  prompts: [{ label: 'My kitchen', action: 'open_kitchen', text: 'What can I make tonight from what I have?' }],
};

// What App.jsx does: kitsOn is reloaded after a change, and the window gets the fresh kit.
function Host() {
  const [kitsOn, setKitsOn] = useState([{ ...baseKit, answers: store.answers }]);
  const loadKits = async () => { const v = await mockInvoke('list_kits'); setKitsOn(v.kits.filter((k) => k.enabled)); };
  return <KitchenModal kit={kitsOn.find((k) => k.id === 'kitchen')} userId="u" onClose={() => {}} onChanged={loadKits} onAsk={onAsk} notify={notify} startOpen={startOpen} />;
}
const onAsk = jest.fn();

const boxOf = (name) => within(screen.getByText(name).closest('label')).getByRole('checkbox');

test('checking an item puts it on the Grocery list, unchecking takes it off again', async () => {
  store.answers = { diet: 'keto', cupboard: 'rice, flour' };
  render(<Host />);
  expect(screen.getByText('Check to add to your Grocery list.')).toBeInTheDocument();
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_items', expect.anything()));
  expect(boxOf('rice')).not.toBeChecked();      // unchecked: in the kitchen

  fireEvent.click(boxOf('rice'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_add_item', { kitId: 'grocery', userId: 'u', name: 'rice', section: null, quantity: null }));
  await waitFor(() => expect(boxOf('rice')).toBeChecked());
  expect(store.answers.cupboard || 'rice, flour').toBe('rice, flour');   // still part of the kitchen

  // A mistaken check: unchecking a row that was never bought leaves no trace on the Grocery list.
  fireEvent.click(boxOf('rice'));
  await waitFor(() => expect(boxOf('rice')).not.toBeChecked());
  expect(store.grocery).toHaveLength(0);
});

test('unchecking an item with a buying history marks it bought, not forgotten', async () => {
  store.answers = { cupboard: 'rice' };
  store.grocery = [{ id: 5, name: 'Rice', state: 'needed', last_bought: '2026-11-01', bought_count: 2 }];
  render(<Host />);
  await waitFor(() => expect(boxOf('rice')).toBeChecked());   // "Rice" on the list is the cupboard's "rice"
  fireEvent.click(boxOf('rice'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_set_item_state', { memoryId: 5, state: 'bought' }));
  await waitFor(() => expect(boxOf('rice')).not.toBeChecked());
  expect(screen.getAllByText(/rice/i)).toHaveLength(1);       // not repeated under From the Grocery list
});

test('the ✕ removes an item from the kitchen for good and from the Grocery list', async () => {
  store.answers = { diet: 'keto', cupboard: 'rice, flour, chocolate' };
  store.grocery = [{ id: 9, name: 'chocolate', state: 'needed', last_bought: null, bought_count: 0 }];
  render(<Host />);
  await waitFor(() => expect(boxOf('chocolate')).toBeChecked());
  fireEvent.click(screen.getByLabelText('Remove chocolate from your kitchen'));
  await waitFor(() => expect(store.answers.cupboard).toBe('rice, flour'));
  expect(store.answers.diet).toBe('keto');
  expect(mockInvoke).toHaveBeenCalledWith('kit_remove_item', { memoryId: 9 });
  await waitFor(() => expect(screen.queryByText('chocolate')).not.toBeInTheDocument());
  // It is offered again under Usual items, as a button.
  fireEvent.click(screen.getByText('Usual items (2 more)'));
  fireEvent.click(screen.getByText('+ chocolate'));
  await waitFor(() => expect(store.answers.cupboard).toBe('rice, flour, chocolate'));
});

test('an own item is added after the usual ones and survives adding a usual one', async () => {
  store.answers = { cupboard: 'rice' };
  render(<Host />);
  const inputs = screen.getAllByPlaceholderText('Add something…');
  fireEvent.change(inputs[0], { target: { value: 'plantain flour' } });
  fireEvent.keyDown(inputs[0], { key: 'Enter' });
  await waitFor(() => expect(store.answers.cupboard).toBe('rice, plantain flour'));
  fireEvent.click(screen.getAllByText(/Usual items/)[0]);
  fireEvent.click(screen.getByText('+ sugar'));
  await waitFor(() => expect(store.answers.cupboard).toBe('rice, sugar, plantain flour'));
});

test('something new on the Grocery list shows checked, and bought things show unchecked', async () => {
  store.grocery = [
    { id: 7, name: 'Powerade', state: 'needed', last_bought: null, bought_count: 0 },
    { id: 8, name: 'Chicken', state: 'bought', last_bought: localDay(), bought_count: 1 },
    { id: 9, name: 'Old thing', state: 'bought', last_bought: '2026-01-01', bought_count: 1 },
    { id: 10, name: 'Gone', state: 'removed', last_bought: null, bought_count: 0 },
  ];
  render(<Host />);
  await screen.findByText('Powerade');
  expect(boxOf('Powerade')).toBeChecked();
  expect(boxOf('Chicken')).not.toBeChecked();
  expect(screen.queryByText('Old thing')).not.toBeInTheDocument();   // bought more than two weeks ago
  expect(screen.queryByText('Gone')).not.toBeInTheDocument();

  // "I have it after all": unchecked, it is bought and stays in the kitchen.
  fireEvent.click(boxOf('Powerade'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_set_item_state', { memoryId: 7, state: 'bought' }));
  await waitFor(() => expect(boxOf('Powerade')).not.toBeChecked());
  // Out of chicken: checked, it is on the list again.
  fireEvent.click(boxOf('Chicken'));
  await waitFor(() => expect(boxOf('Chicken')).toBeChecked());
});

const CHILI = { id: 9, name: 'Chili', text: 'Chili\n\n- 1 lb ground beef\n- 1 can beans\n\nSimmer for an hour.', saved: '2026-12-09' };
const typeDish = (dish) => {
  fireEvent.change(screen.getByLabelText('What did you make?'), { target: { value: dish } });
  fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
};
const boxGone = (dish) => waitFor(() => expect(screen.queryByRole('group', { name: `About the ${dish}` })).not.toBeInTheDocument());

// Matt, 2026-12-20: "if you're cooking from memory and type only the kitchen name, say meatloaf
// into the kitchen, why are you trying to create a recipe and save it that has no recipe?"
test('a dish that was only typed has no recipe, so nothing is asked about one', async () => {
  render(<Host />);
  typeDish('meatloaf');
  await screen.findByLabelText(/^Leftovers of meatloaf: clears/);
  expect(screen.getByLabelText('What did you make?')).toHaveValue('');
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  expect(screen.queryByRole('group', { name: 'About the meatloaf' })).not.toBeInTheDocument();
  expect(store.recipes).toEqual([]);
  expect(store.meals[0].verdict).toBe('');
});

test('a dish with a saved recipe is asked once: Save this to your recipes? A note becomes the last line of the recipe', async () => {
  store.recipes = [CHILI];
  render(<Host />);
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  typeDish('chili');
  const card = await screen.findByRole('group', { name: 'About the chili' });
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  // The three answers, and none of the old ones.
  expect(within(card).getByText('Save as it was')).toBeInTheDocument();
  expect(within(card).getByText('No')).toBeInTheDocument();
  expect(screen.queryByText('Not again')).not.toBeInTheDocument();
  fireEvent.click(within(card).getByText('Save with a note'));
  const box = within(card).getByLabelText('Your note for the chili recipe');
  // Back takes the note box away again and nothing is answered.
  fireEvent.click(within(card).getByText('Back'));
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  expect(store.meals[0].verdict).toBe('');
  expect(box).not.toBeInTheDocument();
  fireEvent.click(within(card).getByText('Save with a note'));
  fireEvent.change(within(card).getByLabelText('Your note for the chili recipe'), { target: { value: 'less paprika' } });
  fireEvent.click(within(card).getByText('Save'));
  await waitFor(() => expect(store.recipes[0].text).toBe(`${CHILI.text}\n\nNote: less paprika.`));
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_recipe_note', { memoryId: 9, note: 'less paprika' });
  await waitFor(() => expect(store.meals[0].verdict).toBe('kept'));
  // Answered: the question is gone, the dish stays with its Recipe link, and the note shows in the recipe.
  await boxGone('chili');
  const kept = screen.getByTestId(`meal-${store.meals[0].id}`);
  expect(within(kept).queryByLabelText(/What to change next time/)).not.toBeInTheDocument();
  fireEvent.click(within(kept).getByLabelText('Recipe for chili'));
  expect(screen.getByTestId(`meal-recipe-${store.meals[0].id}`)).toHaveTextContent('Note: less paprika.');
});

test('Save as it was records the answer and changes nothing in the recipe; an empty note does the same', async () => {
  store.recipes = [CHILI];
  const view = render(<Host />);
  typeDish('chili');
  let card = await screen.findByRole('group', { name: 'About the chili' });
  fireEvent.click(within(card).getByText('Save as it was'));
  await waitFor(() => expect(store.meals[0].verdict).toBe('kept'));
  await boxGone('chili');
  expect(store.recipes).toEqual([CHILI]);
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_recipe_note', expect.anything());
  // Not asked again the next time the Kitchen is opened.
  view.unmount();
  const { unmount: closeAgain } = render(<Host />);
  await screen.findByTestId(`meal-${store.meals[0].id}`);
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  // Save with a note, with nothing typed: kept as it was.
  closeAgain();
  store.meals = [{ ...store.meals[0], verdict: '' }];
  render(<Host />);
  card = await screen.findByRole('group', { name: 'About the chili' });
  fireEvent.click(within(card).getByText('Save with a note'));
  fireEvent.click(within(card).getByText('Save'));
  await waitFor(() => expect(store.meals[0].verdict).toBe('kept'));
  expect(store.recipes).toEqual([CHILI]);
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_recipe_note', expect.anything());
});

// Matt, 2026-12-20, on "I made it" keeping the recipe at once: "No on a meal that already has
// a recipe" is then followed by one more question.
test('No is followed by "Remove its recipe too?": the recipe goes or stays, and the dish is not kept', async () => {
  store.recipes = [CHILI];
  const view = render(<Host />);
  typeDish('chili');
  let card = await screen.findByRole('group', { name: 'About the chili' });
  fireEvent.click(within(card).getByText('No'));
  await within(card).findByText(/Remove its recipe too\?/);
  await waitFor(() => expect(store.meals[0].verdict).toBe('no'));
  expect(store.recipes).toEqual([CHILI]);
  fireEvent.click(within(card).getByText('Remove the recipe'));
  await waitFor(() => expect(store.recipes).toEqual([]));
  await boxGone('chili');
  // Made today: it is still listed, for its leftovers, and has no Recipe link any more.
  expect(within(screen.getByTestId(`meal-${store.meals[0].id}`)).queryByLabelText(/^Recipe for/)).not.toBeInTheDocument();

  // The other answer keeps the recipe under Recipes.
  view.unmount();
  store.recipes = [CHILI]; store.meals = [];
  render(<Host />);
  typeDish('chili');
  card = await screen.findByRole('group', { name: 'About the chili' });
  fireEvent.click(within(card).getByText('No'));
  fireEvent.click(await within(card).findByText('Keep the recipe'));
  await boxGone('chili');
  expect(store.recipes).toEqual([CHILI]);
  expect(store.meals[0].verdict).toBe('no');
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
});

test('a dish answered No that has no leftovers left is off the list at once, and its recipe is still asked about', async () => {
  store.recipes = [CHILI];
  store.meals = [{ id: 7, name: 'Chili', made: inDays(-3), verdict: '', note: '', times: 1, until: '' }];
  render(<Host />);
  const card = await screen.findByRole('group', { name: 'About the Chili' });
  fireEvent.click(within(card).getByText('No'));
  await screen.findByText(/Remove its recipe too\?/);
  await waitFor(() => expect(store.meals).toEqual([]));
  expect(screen.queryByTestId('meal-7')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('Remove the recipe'));
  await waitFor(() => expect(store.recipes).toEqual([]));
  await boxGone('Chili');
});

test('a dish that was answered for is not asked again, a note from before shows under its dish, and a dish can be forgotten', async () => {
  store.recipes = [{ id: 3, name: 'Meatloaf', text: 'Meatloaf\n\n- 2 lb ground beef', saved: '2026-12-01' }];
  store.meals = [
    { id: 1, name: 'Tacos', made: '2026-12-05', verdict: 'kept', note: 'warm the tortillas first', times: 2 },
    { id: 2, name: 'Meatloaf', made: '2026-12-01', verdict: 'kept', note: '', times: 1 },
  ];
  render(<Host />);
  const tacos = await screen.findByTestId('meal-1');
  // Tacos has no recipe: nothing is asked, and its note has nowhere to move to. It stays, as text.
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  expect(within(tacos).getByText(/made 2 times/)).toBeInTheDocument();
  expect(within(tacos).getByText('Your note: warm the tortillas first')).toBeInTheDocument();
  expect(within(tacos).queryByRole('textbox')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('Tacos: Good')).not.toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_recipe_note', expect.anything());
  expect(store.meals[0].note).toBe('warm the tortillas first');

  fireEvent.click(screen.getByLabelText('Forget Meatloaf'));
  await waitFor(() => expect(screen.queryByTestId('meal-2')).not.toBeInTheDocument());
  expect(store.meals).toHaveLength(1);
});

test('every section starts closed with what it holds in the heading, and is closed again the next time the Kitchen is opened', async () => {
  startOpen = undefined;
  store.answers = { cupboard: 'rice, flour' };
  store.grocery = [{ id: 1, name: 'rice', state: 'needed', last_bought: null, bought_count: 0 }];
  const view = render(<Host />);
  expect(screen.queryByLabelText('What did you make?')).not.toBeInTheDocument();
  expect(screen.queryByText('flour')).not.toBeInTheDocument();
  for (const h of screen.getAllByRole('button', { expanded: false })) expect(h).toHaveAttribute('aria-expanded', 'false');
  expect(screen.queryAllByRole('button', { expanded: true })).toHaveLength(0);
  const heading = screen.getByRole('button', { name: /Cupboard/ });
  await waitFor(() => expect(heading).toHaveTextContent('2, 1 on the Grocery list'));
  fireEvent.click(heading);
  expect(screen.getByText('flour')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /Meals you made/ }));
  expect(screen.getByLabelText('What did you make?')).toBeInTheDocument();
  view.unmount();
  render(<Host />);
  expect(screen.queryByText('flour')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('What did you make?')).not.toBeInTheDocument();
});

test('a note from before moves into the dish\'s recipe as its last line, once the dish has a recipe', async () => {
  store.recipes = [{ id: 4, name: 'Brisket', text: 'Brisket\n\n- 1 brisket\n\nSmoke for ten hours.', saved: '2026-12-10' }];
  store.meals = [{ id: 7, name: 'Brisket', made: inDays(-6), verdict: 'kept', note: 'trim more fat', times: 1 }];
  render(<Host />);
  await waitFor(() => expect(store.recipes[0].text).toBe('Brisket\n\n- 1 brisket\n\nSmoke for ten hours.\n\nNote: trim more fat.'));
  await waitFor(() => expect(store.meals[0].note).toBe(''));
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_recipe_note', { memoryId: 4, note: 'trim more fat' });
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_meal_set', { memoryId: 7, verdict: null, note: '' });
  const dish = await screen.findByTestId('meal-7');
  expect(within(dish).queryByText(/Your note:/)).not.toBeInTheDocument();
  expect(store.meals[0].verdict).toBe('kept');
});

// Matt, 2026-12-20: "Why would we save meals that I'm never going to make again?"
test('a dish leaves the list when its leftovers are gone, unless its recipe is kept', async () => {
  store.recipes = [
    { id: 1, name: 'Hearty Lentil Soup', text: 'Soup', saved: '2026-12-09' },
    { id: 2, name: 'Chili', text: 'Chili', saved: '2026-12-09' },
  ];
  store.meals = [
    { id: 10, name: 'Omelet', made: localDay(), verdict: '', note: '', times: 1, until: '' },             // made today: stays for now
    { id: 11, name: 'Stew', made: inDays(-5), verdict: '', note: '', times: 1, until: inDays(1) },         // leftovers: stays
    { id: 12, name: 'Pot roast', made: inDays(-9), verdict: '', note: '', times: 1, until: 'keep' },       // kept until he says: stays
    { id: 13, name: 'lentil soup', made: inDays(-5), verdict: 'kept', note: '', times: 2, until: '' },     // its recipe is kept: stays
    { id: 14, name: 'Chili', made: inDays(-5), verdict: 'no', note: '', times: 1, until: '' },             // answered No, nothing left: goes
    { id: 15, name: 'Scrambled eggs', made: inDays(-5), verdict: '', note: '', times: 1, until: inDays(-1) }, // only typed, nothing left: goes
  ];
  render(<Host />);
  await screen.findByTestId('meal-10');
  await waitFor(() => expect(store.meals.map((m) => m.id)).toEqual([10, 11, 12, 13]));
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_meal_forget', { memoryId: 14 });
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_meal_forget', { memoryId: 15 });
  expect(screen.queryByTestId('meal-14')).not.toBeInTheDocument();
  expect(screen.queryByTestId('meal-15')).not.toBeInTheDocument();
  for (const id of [11, 12, 13]) expect(screen.getByTestId(`meal-${id}`)).toBeInTheDocument();
  // The recipe of the dish that went is not touched.
  expect(store.recipes).toHaveLength(2);
});

test('when the recipes cannot be read, no dish is taken off the list', async () => {
  store.meals = [{ id: 15, name: 'Scrambled eggs', made: inDays(-5), verdict: '', note: '', times: 1, until: '' }];
  mockInvoke.mockImplementation(async (cmd, args) => { if (cmd === 'kitchen_recipes') throw new Error('database is locked'); return bridge(cmd, args); });
  render(<Host />);
  await screen.findByTestId('meal-15');
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_meal_forget', expect.anything());
  expect(store.meals).toHaveLength(1);
});

test('mealStays: leftovers, a dish made today or yesterday, a kept recipe or a note from before keep a dish in the list', () => {
  const today = '2026-12-20';
  const recipes = [{ id: 1, name: 'Chili', text: 'x' }];
  const m = (over) => ({ id: 1, name: 'Meatloaf', made: '2026-12-10', verdict: '', note: '', times: 1, until: '', ...over });
  expect(mealStays(m({}), recipes, today)).toBe(false);
  expect(mealStays(m({ made: '2026-12-19' }), recipes, today)).toBe(true);
  expect(mealStays(m({ until: '2026-12-20' }), recipes, today)).toBe(true);
  expect(mealStays(m({ until: '2026-12-19' }), recipes, today)).toBe(false);
  expect(mealStays(m({ until: 'keep' }), recipes, today)).toBe(true);
  expect(mealStays(m({ note: 'more salt' }), recipes, today)).toBe(true);
  expect(mealStays(m({ name: 'chili' }), recipes, today)).toBe(true);
  expect(mealStays(m({ name: 'chili', verdict: 'kept' }), recipes, today)).toBe(true);
  expect(mealStays(m({ name: 'chili', verdict: 'no' }), recipes, today)).toBe(false);
  expect(mealStays(m({ name: 'chili', verdict: 'no', until: '2026-12-22' }), recipes, today)).toBe(true);
});

// Kept code, switched off in the app (utils/weekPlan.js): this test runs it with the week on.
test('this week: eight days, a dish typed on a day is planned, Made it moves it to the meals, and Plan my week asks Zynkbot', async () => {
  setWeekPlanForTests(true);
  render(<Host />);
  await waitFor(() => expect(screen.getByText('nothing planned')).toBeInTheDocument());
  const boxes = screen.getAllByLabelText(/^Dinner on /);
  expect(boxes).toHaveLength(8);
  expect(boxes[0]).toHaveAccessibleName(/^Dinner on Today, /);
  expect(boxes[1]).toHaveAccessibleName(/^Dinner on Tomorrow, /);
  // Type a dish on tomorrow and leave the box: it is planned.
  fireEvent.change(boxes[1], { target: { value: 'chili' } });
  fireEvent.blur(boxes[1]);
  await waitFor(() => expect(screen.getByText('1 planned')).toBeInTheDocument());
  expect(screen.getAllByLabelText(/^Dinner on /)[1]).toHaveValue('chili');
  // Made it: the dish is in Meals you made and the day is clear.
  fireEvent.click(screen.getByRole('button', { name: 'Made chili' }));
  await waitFor(() => expect(screen.getByText('nothing planned')).toBeInTheDocument());
  expect(screen.getByText('chili')).toBeInTheDocument();
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  // Plan my week sends the question to Zynkbot.
  fireEvent.click(screen.getByRole('button', { name: 'Plan my week' }));
  expect(onAsk).toHaveBeenCalledWith(expect.stringMatching(/^Plan my dinners for the next seven days/));
});

test('a dish made today has leftovers that clear in four days; a tap keeps them or ends them', async () => {
  render(<Host />);
  fireEvent.change(await screen.findByLabelText('What did you make?'), { target: { value: 'brisket' } });
  fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
  const left = await screen.findByLabelText(/^Leftovers of brisket: clears/);
  fireEvent.click(left);
  fireEvent.click(screen.getByText('Keep until I say'));
  await waitFor(() => expect(screen.getByLabelText('Leftovers of brisket: kept until you say')).toBeInTheDocument());
  fireEvent.click(screen.getByLabelText('Leftovers of brisket: kept until you say'));
  fireEvent.click(screen.getByText('Finished'));
  await waitFor(() => expect(screen.getByLabelText('Leftovers of brisket: none counted')).toBeInTheDocument());
});

test('the freezer counts: + and − change a count, − at one takes the thing out, and a typed "3 chilis" adds three', async () => {
  store.answers = { freezer: 'chili ×2, hamburger (1 lb) ×6' };
  render(<Host />);
  expect(await screen.findByLabelText('2 chili')).toBeInTheDocument();
  expect(screen.getByLabelText('6 hamburger (1 lb)')).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('One chili more'));
  await waitFor(() => expect(screen.getByLabelText('3 chili')).toBeInTheDocument());
  expect(store.answers.freezer).toBe('chili ×3, hamburger (1 lb) ×6');
  fireEvent.click(screen.getByLabelText('One hamburger (1 lb) less'));
  await waitFor(() => expect(screen.getByLabelText('5 hamburger (1 lb)')).toBeInTheDocument());
  // The hamburger's box puts plain "hamburger" on the Grocery list.
  fireEvent.click(screen.getByLabelText('hamburger (1 lb), add to the Grocery list'));
  await waitFor(() => expect(store.grocery.map((i) => i.name)).toEqual(['hamburger']));
  expect(await screen.findByLabelText('hamburger (1 lb), on the Grocery list')).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Add to Freezer'), { target: { value: '3 chilis' } });
  fireEvent.keyDown(screen.getByLabelText('Add to Freezer'), { key: 'Enter' });
  await waitFor(() => expect(screen.getByLabelText('3 chilis')).toBeInTheDocument());
  expect(store.answers.freezer).toBe('chili ×3, hamburger (1 lb) ×5, chilis ×3');
  // A usual item goes in as one, ahead of the user's own things; − at one takes it out.
  fireEvent.click(screen.getByText('Usual items (3 more)'));
  fireEvent.click(screen.getByText('+ pizza'));
  await waitFor(() => expect(screen.getByLabelText('1 pizza')).toBeInTheDocument());
  expect(store.answers.freezer).toBe('pizza ×1, chili ×3, hamburger (1 lb) ×5, chilis ×3');
  fireEvent.click(screen.getByLabelText('One pizza less'));
  await waitFor(() => expect(screen.queryByLabelText('1 pizza')).not.toBeInTheDocument());
  expect(store.answers.freezer).toBe('chili ×3, hamburger (1 lb) ×5, chilis ×3');
});

test('Froze it moves a dish into the freezer, so many portions, and ends its leftovers in the fridge', async () => {
  localStorage.clear();
  render(<Host />);
  fireEvent.change(await screen.findByLabelText('What did you make?'), { target: { value: 'chili' } });
  fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
  fireEvent.click(await screen.findByLabelText(/^Leftovers of chili: clears/));
  fireEvent.click(screen.getByText('Froze it'));
  fireEvent.click(screen.getByLabelText('One portion more'));
  fireEvent.click(screen.getByLabelText('One portion more'));
  expect(screen.getByLabelText('3 portion')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Into the freezer'));
  await waitFor(() => expect(screen.getByLabelText('Leftovers of chili: none counted')).toBeInTheDocument());
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_freeze', { memoryId: 500, count: 3 });
  await waitFor(() => expect(screen.getByLabelText('3 chili')).toBeInTheDocument());
  // The three portions are the dish itself: the window does not ask whether making the chili used them up.
  expect(screen.queryByText(/What is left\?/)).not.toBeInTheDocument();
  expect(screen.queryByRole('group', { name: 'About the chili' })).not.toBeInTheDocument();
});

test('a dish with no leftovers counted says "Leftovers?", and a tap gives them', async () => {
  store.meals = [{ id: 501, name: 'brisket', made: localDay(), verdict: '', note: '', times: 1, until: '' }];
  render(<Host />);
  fireEvent.click(await screen.findByLabelText('Leftovers of brisket: none counted'));
  expect(screen.queryByText('Finished')).not.toBeInTheDocument();
  expect(screen.getByText('Froze it')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Keep until I say'));
  await waitFor(() => expect(screen.getByLabelText('Leftovers of brisket: kept until you say')).toBeInTheDocument());
});

// ---- Recipes (recipes.rs, 2026-12-09). Made-up dishes throughout. ----
const SOUP = '## Hearty Lentil Soup\n\n- 1 cup red lentils\n- 4 cups broth\n\nSimmer for 25 minutes.';

test('recipes: a tap on a name opens the text as it was saved; Change renames it; Remove asks first', async () => {
  store.recipes = [
    { id: 1, name: 'Hearty Lentil Soup', text: SOUP, saved: '2026-12-09' },
    { id: 2, name: 'Lemon herb salmon', text: 'Roast 2 fillets at 400 degrees for 12 minutes.', saved: '2026-12-09' },
  ];
  render(<Host />);
  const soup = await screen.findByTestId('recipe-1');
  expect(screen.getByRole('button', { name: /^Recipes/ })).toHaveTextContent('2');
  expect(within(soup).queryByText(/1 cup red lentils/)).not.toBeInTheDocument();   // names only, until one is tapped
  fireEvent.click(within(soup).getByRole('button', { name: 'Hearty Lentil Soup' }));
  // The text exactly, line breaks and all.
  expect(within(soup).getByText((_, el) => el.textContent === SOUP)).toBeInTheDocument();

  fireEvent.click(within(soup).getByLabelText('Change Hearty Lentil Soup'));
  fireEvent.change(within(soup).getByLabelText('Name of the recipe'), { target: { value: 'Sunday soup' } });
  fireEvent.click(within(soup).getByText('Save'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_recipe_set', { memoryId: 1, name: 'Sunday soup', text: SOUP }));
  await waitFor(() => expect(within(screen.getByTestId('recipe-1')).getByRole('button', { name: 'Sunday soup' })).toBeInTheDocument());
  expect(store.recipes[0].text).toBe(SOUP);   // a new name leaves the text alone

  // Remove asks first, and "no" keeps the recipe.
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(await within(screen.getByTestId('recipe-1')).findByLabelText('Remove Sunday soup'));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledWith('Remove the recipe "Sunday soup"? Its text is deleted for good.'));
  expect(store.recipes).toHaveLength(2);
  fireEvent.click(within(screen.getByTestId('recipe-1')).getByLabelText('Remove Sunday soup'));
  await waitFor(() => expect(screen.queryByTestId('recipe-1')).not.toBeInTheDocument());
  expect(store.recipes.map((r) => r.name)).toEqual(['Lemon herb salmon']);
});

test('Add a recipe: one pasted in is kept under its name, Save waits for both, and the same text twice is one recipe', async () => {
  const text = '200 g pasta\n2 tomatoes\n\nBoil the pasta for 10 minutes.';
  render(<Host />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_recipes', { userId: 'u' }));
  expect(screen.getByRole('button', { name: /^Recipes/ })).toHaveTextContent('none yet');
  fireEvent.click(screen.getByText('Add a recipe'));
  const save = screen.getByText('Save');
  expect(save).toBeDisabled();
  fireEvent.change(screen.getByLabelText('Name of the recipe'), { target: { value: 'Tomato basil pasta' } });
  expect(save).toBeDisabled();
  fireEvent.change(screen.getByLabelText('The recipe'), { target: { value: `${text}\n` } });
  expect(save).toBeEnabled();
  fireEvent.click(save);
  await waitFor(() => expect(store.recipes).toHaveLength(1));
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_recipe_add', { userId: 'u', name: 'Tomato basil pasta', text });
  // It is open once saved, and the form is gone.
  const row = await screen.findByTestId('recipe-900');
  expect(within(row).getByText(/Boil the pasta for 10 minutes\./)).toBeInTheDocument();
  expect(screen.queryByLabelText('The recipe')).not.toBeInTheDocument();

  // The same text again: nothing new, and the window says which recipe holds it.
  fireEvent.click(screen.getByText('Add a recipe'));
  fireEvent.change(screen.getByLabelText('Name of the recipe'), { target: { value: 'Pasta again' } });
  fireEvent.change(screen.getByLabelText('The recipe'), { target: { value: text } });
  fireEvent.click(screen.getByText('Save'));
  await waitFor(() => expect(notify).toHaveBeenCalledWith('That recipe is already saved, as Tomato basil pasta.'));
  expect(store.recipes).toHaveLength(1);

  // Cancel leaves everything as it was.
  fireEvent.click(await screen.findByText('Add a recipe'));
  fireEvent.change(screen.getByLabelText('Name of the recipe'), { target: { value: 'Never mind' } });
  fireEvent.click(screen.getByText('Cancel'));
  expect(screen.queryByLabelText('Name of the recipe')).not.toBeInTheDocument();
  expect(store.recipes).toHaveLength(1);
});

test('a dish under Meals you made that has a recipe offers it, and a dish without one does not', async () => {
  store.meals = [
    { id: 1, name: 'lentil soup', made: '2026-12-05', verdict: 'kept', note: '', times: 1 },
    { id: 2, name: 'Meatloaf', made: '2026-12-01', verdict: '', note: '', times: 1, until: 'keep' },
  ];
  store.recipes = [{ id: 1, name: 'Hearty Lentil Soup', text: SOUP, saved: '2026-12-09' }];
  render(<Host />);
  const dish = await screen.findByTestId('meal-1');
  const link = await within(dish).findByLabelText('Recipe for lentil soup');
  expect(within(screen.getByTestId('meal-2')).queryByLabelText(/^Recipe for/)).not.toBeInTheDocument();
  fireEvent.click(link);
  expect(screen.getByTestId('meal-recipe-1')).toHaveTextContent('1 cup red lentils');
  fireEvent.click(link);
  expect(screen.queryByTestId('meal-recipe-1')).not.toBeInTheDocument();
});

test('recipeFor: the same name, or the one recipe whose name covers the dish; two that fit are no answer', () => {
  const all = [{ id: 1, name: 'Hearty Lentil Soup' }, { id: 2, name: 'Bean soup' }, { id: 3, name: 'Tacos' }];
  expect(recipeFor(all, 'lentil soup')?.id).toBe(1);
  expect(recipeFor(all, 'BEAN SOUP')?.id).toBe(2);
  expect(recipeFor(all, 'taco')?.id).toBe(3);
  expect(recipeFor(all, 'soup')).toBeNull();
  expect(recipeFor(all, 'meatloaf')).toBeNull();
  expect(recipeFor(null, 'tacos')).toBeNull();
});

test('after a dinner was suggested the window offers Something else, which closes it and asks', async () => {
  store.answers = { cupboard: 'rice' };
  const onClose = jest.fn(); const onSomethingElse = jest.fn();
  const { rerender } = render(<KitchenModal kit={{ ...baseKit, answers: store.answers }} userId="u" onClose={onClose} onAsk={onAsk} notify={notify} startOpen={startOpen} />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_items', expect.anything()));
  expect(screen.getByRole('button', { name: 'What can I make tonight?' })).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Something else' })).not.toBeInTheDocument();
  rerender(<KitchenModal kit={{ ...baseKit, answers: store.answers }} userId="u" onClose={onClose} onAsk={onAsk} notify={notify} startOpen={startOpen} onSomethingElse={onSomethingElse} />);
  fireEvent.click(screen.getByRole('button', { name: 'Something else' }));
  expect(onClose).toHaveBeenCalled();
  expect(onSomethingElse).toHaveBeenCalledTimes(1);
  expect(onAsk).not.toHaveBeenCalled();
});

// "What is left?" (Matt, 2026-12-18 and 2026-12-19): Plan my week built a dinner on a brisket
// he had eaten, because the kitchen hears that something was used only when told. First each
// thing was a question with "Used one" or "Used all of it"; he could not say two or three, and
// asked for the freezer's counter and one list.
test('after a dish is made the window lists what its name names, with what is left of each, before the recipe question', async () => {
  localStorage.clear();
  store.recipes = [{ id: 9, name: 'Brisket', text: 'Brisket\n\n- 1 brisket', saved: localDay() }];
  store.answers = { cupboard: 'rice, brisket', freezer: 'ground beef ×6, pizza ×1' };
  store.grocery = [{ id: 31, name: 'Pork chops', state: 'bought', last_bought: localDay(), bought_count: 1 }];
  render(<Host />);
  const made = async (dish) => {
    fireEvent.change(screen.getByLabelText('What did you make?'), { target: { value: dish } });
    fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
    return screen.findByRole('group', { name: `About the ${dish}` });
  };
  // A shelf item: "Used up" takes it out of the kitchen; rice, not named by the dish, stays.
  let card = await made('brisket');
  expect(within(card).getByText(/What is left\?/)).toBeInTheDocument();
  expect(within(card).queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  expect(within(card).queryByRole('group', { name: 'rice' })).not.toBeInTheDocument();
  fireEvent.click(within(within(card).getByRole('group', { name: 'brisket' })).getByLabelText('Used up'));
  fireEvent.click(within(card).getByText('Done'));
  await waitFor(() => expect(store.answers.cupboard).toBe('rice'));
  // Brisket has a saved recipe: its question comes after the list. The dishes below have none.
  await within(card).findByText(/Save this to your recipes\?/);
  fireEvent.click(within(card).getByText('Save as it was'));
  await boxGone('brisket');

  // The freezer counts: its own number, lowered to what is left. It does not go above what was there.
  card = await made('ground beef tacos');
  const beef = within(card).getByRole('group', { name: 'ground beef' });
  expect(within(beef).getByLabelText('6 ground beef left')).toBeInTheDocument();
  expect(within(beef).queryByLabelText('Used up')).not.toBeInTheDocument();
  fireEvent.click(within(beef).getByLabelText('One more ground beef'));
  expect(within(beef).getByLabelText('6 ground beef left')).toBeInTheDocument();
  fireEvent.click(within(beef).getByLabelText('One less ground beef'));
  fireEvent.click(within(beef).getByLabelText('One less ground beef'));
  expect(within(beef).getByLabelText('4 ground beef left')).toBeInTheDocument();
  expect(store.answers.freezer).toBe('ground beef ×6, pizza ×1');
  // Some left and more wanted: on the Grocery list as running low.
  fireEvent.click(within(beef).getByLabelText('Buy more'));
  fireEvent.click(within(card).getByText('Done'));
  await waitFor(() => expect(store.answers.freezer).toBe('pizza ×1, ground beef ×4'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_add_item', { kitId: 'grocery', userId: 'u', name: 'ground beef', section: null, quantity: null, left: true }));
  await boxGone('ground beef tacos');

  // Something bought from the Grocery list, used up and wanted again: back on the list, as out.
  card = await made('pork chops with cheddar');
  const chops = within(card).getByRole('group', { name: 'Pork chops' });
  fireEvent.click(within(chops).getByLabelText('Used up'));
  fireEvent.click(within(chops).getByLabelText('Buy more'));
  fireEvent.click(within(card).getByText('Done'));
  await waitFor(() => expect(store.grocery[0].state).toBe('needed'));
  expect(mockInvoke).toHaveBeenCalledWith('kit_add_item', { kitId: 'grocery', userId: 'u', name: 'Pork chops', section: null, quantity: null, left: false });
  await boxGone('pork chops with cheddar');

  // "Done" with nothing touched changes nothing, and nothing is listed twice or for a dish that names nothing.
  card = await made('pizza night');
  expect(within(card).getByLabelText('1 pizza left')).toBeInTheDocument();
  fireEvent.click(within(card).getByText('Done'));
  await boxGone('pizza night');
  expect(store.answers.freezer).toBe('pizza ×1, ground beef ×4');
  expect(screen.queryByText(/What is left\?/)).not.toBeInTheDocument();
});

// Two things in one dish are one list with one Done; the last of a counted thing takes its entry away.
test('a dish that names two things lists both, and lowering the freezer to none removes the entry', async () => {
  localStorage.clear();
  store.answers = { cupboard: 'rice', freezer: 'ground beef ×2' };
  store.grocery = [];
  render(<Host />);
  fireEvent.change(await screen.findByLabelText('What did you make?'), { target: { value: 'Ground beef and rice bake' } });
  fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
  const card = await screen.findByRole('group', { name: 'About the Ground beef and rice bake' });
  const beef = within(card).getByRole('group', { name: 'ground beef' });
  within(card).getByRole('group', { name: 'rice' });
  fireEvent.click(within(beef).getByLabelText('One less ground beef'));
  fireEvent.click(within(beef).getByLabelText('One less ground beef'));
  fireEvent.click(within(beef).getByLabelText('One less ground beef'));
  expect(within(beef).getByLabelText('0 ground beef left')).toBeInTheDocument();
  fireEvent.click(within(card).getByText('Done'));
  await waitFor(() => expect(store.answers.freezer).toBe(''));
  expect(store.answers.cupboard).toBe('rice');
  await boxGone('Ground beef and rice bake');
});

test('usedBy: every word of the thing is in the dish; amounts and small words do not count', () => {
  const { usedBy, nameWords, madeLately } = require('../utils/kitchenUsed');
  const things = [{ name: '2lb 85/15 ground beef' }, { name: 'chicken broth' }, { name: 'chicken thighs' }, { name: 'eggs' }, { name: 'frozen peas' }];
  expect(usedBy('Ground beef taco bowl', things).map((t) => t.name)).toEqual(['2lb 85/15 ground beef']);
  expect(usedBy('chicken thighs in peanut sauce', things).map((t) => t.name)).toEqual(['chicken thighs']);
  expect(usedBy('Egg and pea fried rice', things).map((t) => t.name)).toEqual(['eggs', 'frozen peas']);
  expect(usedBy('lentil soup', things)).toEqual([]);
  expect(nameWords('2lb 85/15 Ground Beef (2 lb)')).toEqual(['ground', 'beef']);
  expect(madeLately('2026-12-18', '2026-12-18') && madeLately('2026-12-17', '2026-12-18')).toBe(true);
  expect(madeLately('2026-12-10', '2026-12-18')).toBe(false);
});

// Matt, 2026-12-18: Plan my week made "all these meals pop up that I didn't necessarily decide on".
// Kept code, switched off in the app (utils/weekPlan.js): this test runs it with the week on.
test('suggested dinners are kept one by one or all at once, and the rest can be cleared; the week opens by itself for them', async () => {
  setWeekPlanForTests(true);
  startOpen = {};
  const day = (n) => { const d = new Date(); d.setDate(d.getDate() + n); return localDay(d); };
  store.answers = { cupboard: 'rice, brisket' };
  store.week = [{ id: 701, day: day(1), dish: 'Brisket', suggested: true }, { id: 702, day: day(2), dish: 'Tuna salad', suggested: true }, { id: 703, day: day(3), dish: 'Tacos', suggested: false }];
  const was = mockInvoke.getMockImplementation();
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'kitchen_plan_keep') { store.week = store.week.map((p) => (p.id === args.memoryId ? { ...p, suggested: false } : p)); return store.week.find((p) => p.id === args.memoryId); }
    if (cmd === 'kitchen_plan_drop_suggested') { const n = store.week.filter((p) => p.suggested).length; store.week = store.week.filter((p) => !p.suggested); return n; }
    return was(cmd, args);
  });
  render(<Host />);
  const group = await screen.findByRole('group', { name: 'Suggested dinners' });
  expect(within(group).getByText(/Zynkbot suggested 2 dinners/)).toBeInTheDocument();
  expect(screen.getByText('1 planned, 2 to choose from')).toBeInTheDocument();
  // What a dinner uses from the kitchen is said under it; a chosen dinner has Made it, a suggested one Keep.
  const first = screen.getByTestId(`plan-${day(1)}`);
  expect(within(first).getByText(/Suggested, not planned yet\. Uses your brisket\./)).toBeInTheDocument();
  expect(within(first).queryByText('Made it')).not.toBeInTheDocument();
  expect(within(screen.getByTestId(`plan-${day(3)}`)).getByText('Made it')).toBeInTheDocument();
  fireEvent.click(within(first).getByLabelText('Keep Brisket'));
  await waitFor(() => expect(store.week.find((p) => p.id === 701).suggested).toBe(false));
  await within(screen.getByTestId(`plan-${day(1)}`)).findByText('Made it');
  await screen.findByText(/Zynkbot suggested a dinner/);
  fireEvent.click(screen.getByText('Clear the rest'));
  await waitFor(() => expect(store.week.map((p) => p.id)).toEqual([701, 703]));
  await waitFor(() => expect(screen.queryByRole('group', { name: 'Suggested dinners' })).not.toBeInTheDocument());
});

// The model on the device chosen: one line at the top says its suggestions can be wrong
// (Matt, 2026-12-19). With any other model the line is not there.
test('a note about the model on this device stands at the top only while that model is chosen', async () => {
  const { rerender } = render(<KitchenModal kit={{ ...baseKit, answers: store.answers }} userId="u" onClose={() => {}} onAsk={onAsk} notify={notify} startOpen={startOpen} />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_prep', { userId: 'u' }));
  expect(screen.queryByRole('note')).not.toBeInTheDocument();
  rerender(<KitchenModal kit={{ ...baseKit, answers: store.answers }} userId="u" onClose={() => {}} onAsk={onAsk} notify={notify} startOpen={startOpen} ownModel />);
  expect(screen.getByRole('note')).toHaveTextContent('Note: You are using the model on this device. It is small, and its cooking suggestions can be wrong. For better answers, choose a larger model.');
});

// Meal prep (Matt, 2026-12-18) stands in the place of Plan my week: "a way for you to look at
// what was in your kitchen and then do meal prep, where you cook a large amount of chili,
// freeze most of it." The week of dinners is set aside: nothing of it shows, whatever is saved.
test('the window has no This week and no Plan my week; Meal prep closes it and asks Zynkbot', async () => {
  store.week = [{ id: 701, day: inDays(1), dish: 'Brisket', suggested: true }, { id: 703, day: inDays(3), dish: 'Tacos', suggested: false }];
  const onClose = jest.fn();
  render(<KitchenModal kit={{ ...baseKit, answers: store.answers }} userId="u" onClose={onClose} onAsk={onAsk} notify={notify} startOpen={startOpen} />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_prep', { userId: 'u' }));
  expect(screen.queryByRole('button', { name: /This week/ })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Plan my week' })).not.toBeInTheDocument();
  expect(screen.queryByLabelText(/^Dinner on /)).not.toBeInTheDocument();
  expect(screen.queryByText(/Zynkbot suggested/)).not.toBeInTheDocument();
  expect(screen.queryByText('Tacos')).not.toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_week', expect.anything());
  // The button says what it is for in a line under it, and sends its own sentence.
  expect(screen.getByText(/Zynkbot suggests dishes worth cooking in a large batch from what you have\./)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Meal prep' }));
  expect(onClose).toHaveBeenCalled();
  expect(onAsk).toHaveBeenCalledWith(MEAL_PREP_ASK);
  expect(MEAL_PREP_ASK).toBe('Help me meal prep from what I have.');
});

test('a dish picked for a large batch is asked about the freezer once: after what it used up, before the recipe question', async () => {
  localStorage.clear();
  store.recipes = [{ id: 9, name: 'Brisket chili', text: 'Brisket chili\n\n- 2 lb brisket', saved: localDay() }];
  store.answers = { cupboard: 'rice, brisket', freezer: 'pizza ×1' };
  store.preps = [{ id: 40, words: 'the brisket one | Big-Batch Brisket Chili | Makes about 10 portions.', day: localDay() }];
  render(<Host />);
  fireEvent.change(await screen.findByLabelText('What did you make?'), { target: { value: 'Brisket chili' } });
  fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
  const card = await screen.findByRole('group', { name: 'About the Brisket chili' });
  // First what it used up, as for any dish.
  expect(within(card).getByRole('group', { name: 'brisket' })).toBeInTheDocument();
  expect(within(card).queryByText(/portions went in the freezer/)).not.toBeInTheDocument();
  fireEvent.click(within(card).getByText('Done'));
  // Then the freezer: four to begin with, + and − change it.
  await within(card).findByText(/How many portions went in the freezer\?/);
  expect(within(card).queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  expect(within(card).getByLabelText('4 portion')).toBeInTheDocument();
  fireEvent.click(within(card).getByLabelText('One portion more'));
  fireEvent.click(within(card).getByLabelText('One portion more'));
  fireEvent.click(within(card).getByLabelText('One portion less'));
  expect(within(card).getByLabelText('5 portion')).toBeInTheDocument();
  fireEvent.click(within(card).getByText('Into the freezer'));
  await within(card).findByText(/Save this to your recipes\?/);
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_prep_frozen', { userId: 'u', prepId: 40, memoryId: 500, count: 5 });
  expect(notify).toHaveBeenCalledWith('In the freezer now: Brisket chili ×5.');
  // Five are in the freezer's list, the pizza is as it was, and the leftovers in the fridge stay.
  await waitFor(() => expect(screen.getByLabelText('5 Brisket chili')).toBeInTheDocument());
  expect(store.answers.freezer).toBe('pizza ×1, Brisket chili ×5');
  // The five portions are the dish itself: they are not listed as something the dish used
  // (seen in the phone-shaped view, 2026-12-18), and the question about its recipe stays.
  expect(within(card).queryByText(/What is left\?/)).not.toBeInTheDocument();
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  expect(screen.getByLabelText(/^Leftovers of Brisket chili: clears/)).toBeInTheDocument();
  expect(within(card).queryByText(/portions went in the freezer/)).not.toBeInTheDocument();
});

test('"None" leaves the freezer alone and is not asked again; a dish that was not picked is never asked', async () => {
  localStorage.clear();
  store.answers = { freezer: 'pizza ×1' };
  store.recipes = [{ id: 8, name: 'Scrambled eggs', text: 'Scrambled eggs\n\n- 3 eggs', saved: localDay() }, { id: 9, name: 'Chili', text: 'Chili\n\n- beans', saved: localDay() }];
  store.preps = [{ id: 41, words: 'the chili | Big-Batch Beef Chili', day: localDay() }];
  const view = render(<Host />);
  const made = async (dish) => {
    fireEvent.change(await screen.findByLabelText('What did you make?'), { target: { value: dish } });
    fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
    return screen.findByRole('group', { name: `About the ${dish}` });
  };
  // Scrambled eggs was no batch: straight to its recipe question.
  let card = await made('Scrambled eggs');
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  expect(within(card).queryByText(/portions went in the freezer/)).not.toBeInTheDocument();
  fireEvent.click(within(card).getByText('Save as it was'));
  await boxGone('Scrambled eggs');
  // The chili was: asked, and "None" changes nothing in the freezer.
  card = await made('Chili');
  await within(card).findByText(/How many portions went in the freezer\?/);
  fireEvent.click(within(card).getByText('None'));
  await within(card).findByText(/Save this to your recipes\?/);
  // The app is told, with no portions, so the batch is answered for on every device.
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_prep_frozen', { userId: 'u', prepId: 41, memoryId: 501, count: 0 });
  expect(store.preps).toEqual([]);
  expect(notify).not.toHaveBeenCalledWith(expect.stringMatching(/In the freezer now/));
  expect(store.answers.freezer).toBe('pizza ×1');
  // The next time the Kitchen is opened it does not ask again about that dish.
  view.unmount();
  render(<Host />);
  card = await screen.findByRole('group', { name: 'About the Chili' });
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  expect(within(card).queryByText(/portions went in the freezer/)).not.toBeInTheDocument();
});

// Matt's own case: a dish that already has its answer (to "How did it go?" until 2026-12-20,
// to the recipe question since). Until 2026-12-18 the box at the top was shown only for a dish
// without that answer, so such a dish was never asked what it used up or how much of it was frozen.
test('a dish that was answered for before is still asked, each time it is made, what it used up and what went in the freezer', async () => {
  localStorage.clear();
  store.answers = { freezer: 'brisket ×2, pizza ×1' };
  store.recipes = [{ id: 9, name: 'Brisket chili', text: 'Brisket chili\n\n- 2 lb brisket', saved: inDays(-9) }];
  store.meals = [{ id: 500, name: 'Brisket chili', made: inDays(-1), verdict: 'kept', note: '', times: 3, until: inDays(3) }];
  store.preps = [{ id: 40, words: 'the chili | Big-Batch Brisket Chili', day: inDays(-2) }];
  const view = render(<Host />);
  let card = await screen.findByRole('group', { name: 'About the Brisket chili' });
  fireEvent.click(within(within(card).getByRole('group', { name: 'brisket' })).getByLabelText('One less brisket'));
  fireEvent.click(within(card).getByText('Done'));
  await waitFor(() => expect(store.answers.freezer).toBe('pizza ×1, brisket ×1'));
  await within(card).findByText(/How many portions went in the freezer\?/);
  fireEvent.click(within(card).getByText('Into the freezer'));
  await waitFor(() => expect(store.answers.freezer).toBe('pizza ×1, brisket ×1, Brisket chili ×4'));
  // It has its answer to the recipe question: that is not asked again, and the box is gone.
  await waitFor(() => expect(screen.queryByRole('group', { name: 'About the Brisket chili' })).not.toBeInTheDocument());
  expect(screen.queryByText(/Save this to your recipes/)).not.toBeInTheDocument();
  expect(store.meals[0].verdict).toBe('kept');

  // Opened again the same day: nothing is asked twice.
  view.unmount();
  const { unmount: closeSecond } = render(<Host />);
  await screen.findByLabelText('What did you make?');
  expect(screen.queryByRole('group', { name: 'About the Brisket chili' })).not.toBeInTheDocument();

  // The same dish made again today is a new making: the brisket is asked about again. The
  // portions of yesterday's batch are still noted until the app says otherwise; here it does
  // (meals.rs: a dish made again is a new making, of which nothing is frozen yet).
  closeSecond();
  store.meals = [{ ...store.meals[0], made: localDay(), times: 4, frozen: false }];
  render(<Host />);
  card = await screen.findByRole('group', { name: 'About the Brisket chili' });
  expect(within(card).getByText(/What is left\?/)).toBeInTheDocument();
  expect(within(card).getByRole('group', { name: 'brisket' })).toBeInTheDocument();
});

test('a dish made longer ago than yesterday is asked neither question; one not yet answered for is still asked about its recipe', async () => {
  localStorage.clear();
  store.answers = { freezer: 'brisket ×2' };
  store.recipes = [{ id: 9, name: 'Brisket', text: 'Brisket\n\n- 1 brisket', saved: inDays(-9) }];
  store.meals = [{ id: 500, name: 'Brisket', made: inDays(-3), verdict: 'kept', note: '', times: 1, until: '' }];
  store.preps = [{ id: 40, words: 'the brisket | Smoked brisket', day: inDays(-4) }];
  const view = render(<Host />);
  await screen.findByLabelText('What did you make?');
  expect(screen.queryByRole('group', { name: 'About the Brisket' })).not.toBeInTheDocument();
  view.unmount();
  store.meals = [{ ...store.meals[0], verdict: '' }];
  render(<Host />);
  const card = await screen.findByRole('group', { name: 'About the Brisket' });
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  expect(within(card).queryByText(/What is left\?/)).not.toBeInTheDocument();
  expect(within(card).queryByText(/portions went in the freezer/)).not.toBeInTheDocument();
});

// A second device: the portions went into the freezer on the phone. The dish says so (the
// app's note with it), and the window here does not ask whether making it used them up.
test('portions frozen on another device are not asked about here, and a frozen ingredient of the same name still is', async () => {
  localStorage.clear();
  store.answers = { freezer: 'Beef chili ×6, pizza ×1' };
  store.recipes = [{ id: 9, name: 'Beef chili', text: 'Beef chili\n\n- 2 lb ground beef', saved: localDay() }];
  store.meals = [{ id: 500, name: 'Beef chili', made: localDay(), verdict: '', note: '', times: 1, until: inDays(4), frozen: true }];
  const view = render(<Host />);
  let card = await screen.findByRole('group', { name: 'About the Beef chili' });
  expect(within(card).getByText(/Save this to your recipes\?/)).toBeInTheDocument();
  expect(within(card).queryByText(/What is left\?/)).not.toBeInTheDocument();
  // Nothing of this making was frozen: "Brisket" in the freezer is the meat, and it is asked about.
  view.unmount();
  store.answers = { freezer: 'brisket ×1' };
  store.meals = [{ id: 501, name: 'Brisket', made: localDay(), verdict: '', note: '', times: 1, until: inDays(4), frozen: false }];
  render(<Host />);
  card = await screen.findByRole('group', { name: 'About the Brisket' });
  expect(within(card).getByText(/What is left\?/)).toBeInTheDocument();
  expect(within(card).getByRole('group', { name: 'brisket' })).toBeInTheDocument();
});

// ── "Still there?" (Matt, 2026-12-18; built 2026-12-23; kitchen_since.rs) ─────────────────────
// A kitchen with a fridge list, and a host that hands the window its answers as they are stored.
const fridgeKit = { ...baseKit, questions: [...baseKit.questions, { id: 'fridge', text: 'Fridge?', label: 'Fridge', options: ['milk', 'eggs', 'chicken'] }] };
function FridgeHost() {
  const [answers, setAnswers] = useState(store.answers);
  return <KitchenModal kit={{ ...fridgeKit, answers }} userId="u" onClose={() => {}} onChanged={() => setAnswers(store.answers)} onAsk={onAsk} notify={notify} startOpen={{ ...ALL_OPEN, fridge: true }} />;
}
const oldChicken = { list: 'fridge', name: 'chicken', entry: 'chicken', since: '2026-12-02', days: 21 };
const oldChili = { list: 'freezer', name: 'chili', entry: 'chili ×3', since: '2026-09-01', days: 113 };

test('Still there? asks about what has been in the fridge or the freezer a long time: Yes keeps it, Gone takes it off its list', async () => {
  store.answers = { fridge: 'milk, chicken', freezer: 'chili ×3, frozen peas' };
  store.since = { on: true, old: [oldChicken, oldChili] };
  render(<FridgeHost />);
  const box = await screen.findByRole('group', { name: 'Still there?' });
  expect(within(box).getByText('These have been in your kitchen for a while. Until you answer, no meal is suggested from them.')).toBeInTheDocument();
  // Each thing as its shelf shows it, with where it is and since when; what is not old is not asked about.
  expect(within(box).getByText('chili ×3')).toBeInTheDocument();
  expect(within(box).getByText(/^in the fridge since .*2/)).toBeInTheDocument();
  expect(within(box).getByText(/^in the freezer since .*1/)).toBeInTheDocument();
  expect(within(box).queryByText('milk')).toBeNull();
  expect(within(box).queryByText('frozen peas')).toBeNull();

  // Yes: the chicken stays on its list and leaves the box.
  fireEvent.click(within(box).getByRole('button', { name: 'chicken is still there' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_still_there', { things: [['fridge', 'chicken']] }));
  await waitFor(() => expect(screen.queryByTestId('still-fridge-chicken')).toBeNull());
  expect(store.answers.fridge).toBe('milk, chicken');

  // Gone: the chili comes off the freezer's list, nothing goes on the Grocery list, and the box goes with its last thing.
  fireEvent.click(screen.getByRole('button', { name: 'chili is gone' }));
  await waitFor(() => expect(store.answers.freezer).toBe('frozen peas'));
  await waitFor(() => expect(screen.queryByRole('group', { name: 'Still there?' })).toBeNull());
  expect(store.answers.fridge).toBe('milk, chicken');
  expect(mockInvoke).not.toHaveBeenCalledWith('kit_add_item', expect.anything());
});

test('Gone takes a thing out of the fridge list too, and All still there answers for every thing in the box', async () => {
  store.answers = { fridge: 'milk, chicken, eggs', freezer: 'chili ×3' };
  store.since = { on: true, old: [{ ...oldChicken, name: 'milk', entry: 'milk' }, oldChicken, oldChili] };
  render(<FridgeHost />);
  const box = await screen.findByRole('group', { name: 'Still there?' });
  fireEvent.click(within(box).getByRole('button', { name: 'chicken is gone' }));
  await waitFor(() => expect(store.answers.fridge).toBe('milk, eggs'));
  await waitFor(() => expect(screen.queryByTestId('still-fridge-chicken')).toBeNull());

  fireEvent.click(screen.getByRole('button', { name: 'All still there' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_still_there', { things: [['fridge', 'milk'], ['freezer', 'chili']] }));
  await waitFor(() => expect(screen.queryByRole('group', { name: 'Still there?' })).toBeNull());
  expect(store.answers).toEqual({ fridge: 'milk, eggs', freezer: 'chili ×3' });
});

test('the checkbox under the lists turns Still there? off and on, and the lists stay as they are', async () => {
  store.answers = { fridge: 'chicken' };
  store.since = { on: true, old: [oldChicken] };
  render(<FridgeHost />);
  const box = await screen.findByRole('group', { name: 'Still there?' });
  // One thing: its own two buttons are enough.
  expect(within(box).queryByRole('button', { name: 'All still there' })).toBeNull();
  const sw = screen.getByRole('checkbox', { name: 'Ask whether old things are still there' });
  expect(sw).toBeChecked();

  fireEvent.click(sw);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_since_switch', { on: false }));
  await waitFor(() => expect(screen.queryByRole('group', { name: 'Still there?' })).toBeNull());
  expect(sw).not.toBeChecked();
  expect(store.answers.fridge).toBe('chicken');

  fireEvent.click(sw);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_since_switch', { on: true }));
  expect(await screen.findByRole('group', { name: 'Still there?' })).toBeInTheDocument();
});

test('with nothing old in the kitchen there is no Still there? box', async () => {
  store.answers = { fridge: 'milk, chicken', freezer: 'chili ×3' };
  render(<FridgeHost />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_since', { userId: 'u' }));
  expect(screen.queryByRole('group', { name: 'Still there?' })).toBeNull();
  expect(screen.getByRole('checkbox', { name: 'Ask whether old things are still there' })).toBeChecked();
});
