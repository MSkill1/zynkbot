/* eslint-disable testing-library/no-node-access, testing-library/prefer-find-by */
import React, { useState } from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitchenModal, { recipeFor } from './KitchenModal';
import { localDay } from './GroceryListModal';

// The Tauri bridge, as the app sees it: set_kit_enabled stores the answers, list_kits reads them back.
const store = { answers: {}, grocery: [], meals: [], week: [], recipes: [] };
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
    store.meals = store.meals.map((x) => (x === m ? { ...x, until: '' } : x));
    const cur = String(store.answers.freezer || '').split(',').map((e) => e.trim()).filter(Boolean);
    const i = cur.findIndex((e) => e.toLowerCase().startsWith(m.name.toLowerCase()));
    const n = (i >= 0 ? Number(/×(\d+)/.exec(cur[i])?.[1] || 1) : 0) + args.count;
    if (i >= 0) cur[i] = `${m.name} ×${n}`; else cur.push(`${m.name} ×${n}`);
    store.answers = { ...store.answers, freezer: cur.join(', ') };
    return store.meals.find((x) => x.id === args.memoryId);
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
  mockInvoke.mockImplementation(bridge); store.answers = {}; store.grocery = []; store.meals = []; store.week = []; store.recipes = [];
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

test('a dish typed in is asked about at the top: how it went, then what to change', async () => {
  render(<Host />);
  expect(screen.queryByText(/How did it go/)).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('What did you make?'), { target: { value: 'chili' } });
  fireEvent.keyDown(screen.getByLabelText('What did you make?'), { key: 'Enter' });
  await screen.findByText('Last time: chili.');
  expect(screen.getByText(/How did it go/)).toBeInTheDocument();
  expect(screen.getByLabelText('What did you make?')).toHaveValue('');

  const card = screen.getByRole('group', { name: 'About the chili' });
  fireEvent.click(within(card).getByText('Good'));
  await within(card).findByText(/Anything to change next time/);
  expect(store.meals[0].verdict).toBe('good');
  fireEvent.change(within(card).getByLabelText('What to change next time you make chili'), { target: { value: 'less paprika' } });
  fireEvent.click(within(card).getByText('Save'));
  await waitFor(() => expect(store.meals[0].note).toBe('less paprika'));
  // Answered: the question is gone, and the dish stays in its section with both.
  await waitFor(() => expect(screen.queryByRole('group', { name: 'About the chili' })).not.toBeInTheDocument());
  const kept = screen.getByTestId(`meal-${store.meals[0].id}`);
  expect(within(kept).getByLabelText('chili: Good')).toHaveAttribute('aria-pressed', 'true');
  expect(within(kept).getByLabelText('What to change next time you make chili')).toHaveValue('less paprika');
});

test('an answered dish is not asked about again; its answer and note can be changed, and it can be forgotten', async () => {
  store.meals = [
    { id: 1, name: 'Tacos', made: '2026-12-05', verdict: 'ok', note: 'warm the tortillas first', times: 2 },
    { id: 2, name: 'Meatloaf', made: '2026-12-01', verdict: '', note: '', times: 1 },
  ];
  render(<Host />);
  const tacos = await screen.findByTestId('meal-1');
  // The newest dish has its answer, so nothing is asked, though an older one has none.
  expect(screen.queryByText(/How did it go/)).not.toBeInTheDocument();
  expect(within(tacos).getByText(/made 2 times/)).toBeInTheDocument();

  fireEvent.click(within(tacos).getByLabelText('Tacos: Not again'));
  await waitFor(() => expect(within(screen.getByTestId('meal-1')).getByLabelText('Tacos: Not again')).toHaveAttribute('aria-pressed', 'true'));
  expect(store.meals[0].verdict).toBe('bad');
  fireEvent.click(within(screen.getByTestId('meal-1')).getByLabelText('Tacos: Not again'));   // tapped again: taken back
  await waitFor(() => expect(store.meals[0].verdict).toBe(''));

  const note = within(screen.getByTestId('meal-1')).getByLabelText('What to change next time you make Tacos');
  fireEvent.change(note, { target: { value: 'two tortillas each' } });
  fireEvent.blur(note);
  await waitFor(() => expect(store.meals[0].note).toBe('two tortillas each'));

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

test('a note typed under a dish has a Save button, which says when it is saved', async () => {
  store.meals = [{ id: 7, name: 'Brisket', made: localDay(), verdict: 'good', note: '', times: 1 }];
  render(<Host />);
  const dish = await screen.findByTestId('meal-7');
  const save = within(dish).getByLabelText('Save the note for Brisket');
  expect(save).toBeDisabled();
  fireEvent.change(within(dish).getByLabelText('What to change next time you make Brisket'), { target: { value: 'trim more fat' } });
  expect(save).toBeEnabled();
  fireEvent.click(save);
  await waitFor(() => expect(store.meals[0].note).toBe('trim more fat'));
  await waitFor(() => expect(within(screen.getByTestId('meal-7')).getByLabelText('Save the note for Brisket')).toHaveTextContent('Saved ✓'));
});

test('this week: eight days, a dish typed on a day is planned, Made it moves it to the meals, and Plan my week asks Zynkbot', async () => {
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
  expect(screen.getByText(/How did it go\?/)).toBeInTheDocument();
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
});

test('a dish with no leftovers counted says "Leftovers?", and a tap gives them', async () => {
  store.meals = [{ id: 501, name: 'brisket', made: '2026-12-01', verdict: 'good', note: '', times: 1, until: '' }];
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
    { id: 1, name: 'lentil soup', made: '2026-12-05', verdict: 'good', note: '', times: 1 },
    { id: 2, name: 'Meatloaf', made: '2026-12-01', verdict: 'ok', note: '', times: 1 },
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
