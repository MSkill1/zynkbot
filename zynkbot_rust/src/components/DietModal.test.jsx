/* eslint-disable testing-library/no-node-access, testing-library/prefer-find-by */
import React from 'react';
import { render, screen, fireEvent, waitFor, within, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import DietModal, { NO_ESTIMATE_NOTE } from './DietModal';
import { localDay } from './GroceryListModal';

// The Tauri bridge as the window sees it: a small food log in memory.
const store = { entries: [], answers: {}, calls: [] };
const numbers = (kcal, carbs, protein = 0, fat = 0, fiber = 0) => ({ kcal, carbs, protein, fat, fiber });
const goalsOf = (a) => ({ kcal: parseFloat(a.kcal) || null, carbs: parseFloat(a.carbs) || null, protein: parseFloat(a.protein) || null, fat: parseFloat(a.fat) || null, way: a.diet || '', online: a.online === 'yes', net: a.net ? a.net === 'yes' : /keto|low carb/i.test(a.diet || '') });
const totalOf = (es) => es.reduce((t, e) => ({ kcal: t.kcal + e.numbers.kcal, carbs: t.carbs + e.numbers.carbs, protein: t.protein + e.numbers.protein, fat: t.fat + e.numbers.fat, fiber: t.fiber + e.numbers.fiber }), numbers(0, 0));
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  store.calls.push([cmd, args]);
  if (cmd === 'diet_view') {
    const entries = store.entries.filter((e) => e.day === args.day);
    const week = [];
    for (let i = 6; i >= 0; i -= 1) { const d = new Date(`${args.day}T12:00:00`); d.setDate(d.getDate() - i); const day = localDay(d); week.push([day, totalOf(store.entries.filter((e) => e.day === day))]); }
    return { goals: goalsOf(store.answers), day: { day: args.day, total: totalOf(entries), entries }, week };
  }
  if (cmd === 'diet_log') {
    const e = { id: 50 + store.entries.length, food: args.text.replace(/^\d+\s+/, ''), amount: (args.text.match(/^\d+/) || [''])[0], meal: args.meal || 'breakfast', day: args.day, grams: 100, numbers: numbers(196, 0.8, 13.6, 14.8), matched: 'Egg, whole, cooked, fried', fdc_id: 173423, source: 'table' };
    store.entries.push(e); return e;
  }
  if (cmd === 'diet_update') { store.entries = store.entries.map((e) => (e.id === args.memoryId ? { ...e, meal: args.change.meal ?? e.meal, amount: args.change.amount ?? e.amount, source: args.change.kcal != null ? 'stated' : 'table', numbers: args.change.kcal != null ? numbers(args.change.kcal, args.change.carbs, args.change.protein, args.change.fat) : e.numbers } : e)); return null; }
  if (cmd === 'diet_estimate_model') return store.estimateModel === undefined ? 'Claude' : store.estimateModel;
  if (cmd === 'diet_favorites') return store.favs || [];
  if (cmd === 'diet_favorite_keep') { const e = store.entries.find((x) => x.id === args.memoryId); store.favs = [...(store.favs || []), { id: 200 + (store.favs || []).length, food: e.food, amount: e.amount, numbers: e.numbers }]; return store.favs[store.favs.length - 1]; }
  if (cmd === 'diet_favorite_forget') { store.favs = store.favs.filter((f) => f.id !== args.memoryId); return null; }
  if (cmd === 'diet_favorite_log') { const f = store.favs.find((x) => x.id === args.memoryId); const e = { id: 300 + store.entries.length, food: f.food, amount: f.amount, meal: args.meal || 'snack', day: args.day, grams: 0, numbers: f.numbers, matched: 'your numbers', source: 'stated' }; store.entries.push(e); return e; }
  if (cmd === 'diet_forget_own') { store.own = (store.own || []).filter((f) => f.food !== args.food); return true; }
  if (cmd === 'diet_own_foods') return store.own || [];
  if (cmd === 'diet_progress') return { goals: goalsOf(store.answers), days: store.progress || [], weights: store.weights || [] };
  if (cmd === 'diet_weight_set') { store.weights = [...(store.weights || []).filter((w) => w.day !== args.day), { id: 70 + (store.weights || []).length, day: args.day, value: args.value, unit: args.unit }]; return null; }
  if (cmd === 'diet_weight_delete') { store.weights = store.weights.filter((w) => w.id !== args.memoryId); return null; }
  if (cmd === 'diet_export') return { name: 'food-log-2026-11-07-to-2026-12-06.csv', path: '/x/food-log.csv', entries: 42, on_phone: false };
  if (cmd === 'diet_online_search') return args.text === 'nothing' ? [] : [{ code: '0037600223188', name: 'Hormel Chili with Beans', brand: 'Hormel', serving: '1 serving (247 g)', serving_g: 247, per100: numbers(109.3, 12.6, 6.1, 4, 2.8) }];
  if (cmd === 'diet_log_product') { store.entries.push({ id: 90, food: args.product.name, amount: args.amount, meal: 'lunch', day: args.day, grams: 494, numbers: numbers(540, 62, 30, 20, 14), matched: `Open Food Facts: ${args.product.name}`, source: 'online', fdc_id: null }); return null; }
  if (cmd === 'diet_online_apply') { store.entries = store.entries.map((e) => (e.id === args.memoryId ? { ...e, source: 'online', matched: `Open Food Facts: ${args.product.name}`, grams: 247, numbers: numbers(270, 31, 15, 10, 7) } : e)); return null; }
  if (cmd === 'diet_delete') { store.entries = store.entries.filter((e) => e.id !== args.memoryId); return null; }
  if (cmd === 'diet_alternatives') return [[1, 'Mushrooms, white, raw'], [2, 'Mushrooms, morel, raw']];
  if (cmd === 'set_kit_enabled') { store.answers = args.answers; return null; }
  throw new Error('unexpected ' + cmd);
};
beforeEach(() => { mockInvoke.mockImplementation(bridge); store.entries = []; store.answers = {}; store.calls = []; store.own = []; store.weights = []; store.progress = []; store.favs = []; try { localStorage.clear(); } catch (_) { /* none */ } });
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
// The microphone as the window sees it: off, unless a test says a recording is running.
const mockVoice = { recording: false, said: '' };
jest.mock('../hooks/useVoiceInput', () => ({ useVoiceInput: () => ({ isRecording: mockVoice.recording, isTranscribing: false, startRecording: async () => {}, stopRecording: async () => { mockVoice.recording = false; return mockVoice.said; } }) }));
jest.mock('./ControlsPage', () => ({ children, title, subtitle }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), R.createElement('div', { 'data-testid': 'subtitle' }, subtitle), children);
});

const kit = { id: 'diet', name: 'Diet', icon: '🥗', enabled: true, answers: {},
  questions: [{ id: 'diet', text: 'Way of eating?' }, { id: 'kcal', label: 'Calories', text: 'Calories a day?' }, { id: 'carbs', label: 'Carbs (g)', text: 'Carbs a day?' }, { id: 'protein', label: 'Protein (g)', text: 'Protein?' }, { id: 'fat', label: 'Fat (g)', text: 'Fat?' }] };
const entry = (over) => ({ id: 1, food: 'eggs', amount: '2', meal: 'breakfast', day: localDay(), grams: 92, numbers: numbers(180, 0.8, 12.5, 13.7), matched: 'Egg, whole, cooked, fried', fdc_id: 173423, source: 'table', ...over });

test('the day shows against the goals, and going over a limit is said', async () => {
  store.answers = { diet: 'keto', kcal: '2500', carbs: '25' };
  store.entries = [entry(), entry({ id: 2, food: 'white rice', amount: '1 cup', meal: 'lunch', numbers: numbers(205, 44.5, 4.3, 0.4) })];
  render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn={false} onClose={() => {}} />);
  await screen.findByText('2 eggs');
  expect(screen.getByTestId('subtitle')).toHaveTextContent('Today: 385 of 2,500 kcal');
  expect(within(screen.getByRole('group', { name: 'Calories' })).getByText(/2,115 left/)).toBeInTheDocument();
  expect(within(screen.getByRole('group', { name: 'Carbs' })).getByText(/20\.3 g over/)).toBeInTheDocument();
  expect(within(screen.getByRole('group', { name: 'Protein' })).getByText(/16\.8 g/)).toBeInTheDocument();   // no goal: the number alone
  expect(screen.getAllByText('breakfast')).toHaveLength(2);   // the section heading and the meal choice
  expect(screen.getAllByText('lunch')).toHaveLength(2);
  expect(screen.getByText(/Better together: with the Kitchen kit on/)).toBeInTheDocument();
  expect(screen.getByText(/keto · 2,500 kcal · 25 g net carbs/)).toBeInTheDocument();
});

test('with net carbs the fiber comes off and the sum is shown; without, carbs are total', async () => {
  store.answers = { diet: 'keto', kcal: '2500', carbs: '25' };
  store.entries = [entry({ id: 3, food: 'steamed broccoli', amount: '1 cup', meal: 'dinner', numbers: numbers(55, 11.2, 3.7, 0.6, 5.1) })];
  const { unmount } = render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn onClose={() => {}} />);
  await screen.findByText('1 cup steamed broccoli');
  expect(screen.getByText(/55 kcal · 6\.1 g net carbs/)).toBeInTheDocument();
  expect(within(screen.getByRole('group', { name: 'Carbs' })).getByText('Net carbs')).toBeInTheDocument();
  expect(within(screen.getByRole('group', { name: 'Carbs' })).getByText(/18\.9 g left/)).toBeInTheDocument();
  expect(within(screen.getByRole('group', { name: 'Fiber' })).getByText('5.1 g')).toBeInTheDocument();
  expect(screen.getByText('Net carbs: 11.2 g carbs less 5.1 g fiber is 6.1 g.')).toBeInTheDocument();
  // A net figure typed for the entry is its carbs with no fiber left to take off.
  fireEvent.click(screen.getByText('1 cup steamed broccoli'));
  expect(screen.getByLabelText('Carbs of this entry')).toHaveValue('6.1');
  expect(screen.getByText(/Numbers you type here, or another food you pick, are kept for the next time you log steamed broccoli/)).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Carbs of this entry'), { target: { value: '3' } });
  fireEvent.click(screen.getByText('Save'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_update', { memoryId: 3, change: expect.objectContaining({ carbs: 3, fiber: 0 }) }));
  unmount();

  // The tick box in the goals turns it off: total carbs, and the fiber line stays.
  store.answers = { diet: 'keto', kcal: '2500', carbs: '25', net: 'no' };
  store.entries = [entry({ id: 3, food: 'steamed broccoli', amount: '1 cup', meal: 'dinner', numbers: numbers(55, 11.2, 3.7, 0.6, 5.1) })];
  render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn onClose={() => {}} />);
  await screen.findByText(/55 kcal · 11\.2 g carbs/);
  expect(screen.queryByText(/Net carbs:/)).not.toBeInTheDocument();
  expect(within(screen.getByRole('group', { name: 'Fiber' })).getByText('5.1 g')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Change goals'));
  const box = screen.getByRole('checkbox', { name: /Count net carbs/ });
  expect(box).not.toBeChecked();
  fireEvent.click(box);
  fireEvent.click(screen.getByText('Save goals'));
  await waitFor(() => expect(store.answers.net).toBe('yes'));
});

test('a note about the model on this device stands at the top only while that model is chosen', async () => {
  const { rerender } = render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} backend="anthropic" />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_estimate_model', { backend: 'anthropic' }));
  expect(screen.queryByRole('note')).not.toBeInTheDocument();
  rerender(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} backend="/data/models/user/Sophro-4B-memory-v1-Q4_0.gguf" />);
  expect(screen.getByRole('note')).toHaveTextContent('Note: You are using the model on this device. It is small and is never asked for calories.');
  expect(screen.getByRole('note')).toHaveTextContent('With a cloud model chosen, those are estimated for you.');
  rerender(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  expect(screen.queryByRole('note')).not.toBeInTheDocument();
});

test('numbers of your own say so and can be forgotten', async () => {
  store.entries = [entry({ id: 4, food: 'bone broth', amount: '1 cup', matched: 'your numbers', source: 'stated', fdc_id: null, numbers: numbers(40, 0, 9, 0) })];
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  fireEvent.click(await screen.findByText('1 cup bone broth'));
  expect(screen.getByText(/These are your numbers for bone broth, used each time you log it/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Forget my numbers for this food'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_forget_own', expect.objectContaining({ userId: 'u', food: 'bone broth' })));
});

test('a typed line is logged for the day shown, and the Kitchen line goes when Kitchen is on', async () => {
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  await screen.findByText(/Nothing logged for today/);
  expect(screen.queryByText(/Better together/)).not.toBeInTheDocument();
  expect(screen.getByText(/No goals set yet/)).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('What did you eat?'), { target: { value: '2 eggs' } });
  fireEvent.change(screen.getByLabelText('Meal'), { target: { value: 'dinner' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_log', { userId: 'u', text: '2 eggs', meal: 'dinner', day: localDay(), backend: null }));
  expect(mockInvoke).toHaveBeenCalledWith('diet_view', { userId: 'u', day: localDay(), weekEnd: localDay() });
  await screen.findByText('2 eggs');
  expect(screen.getByText('196 kcal · 0.8 g carbs')).toBeInTheDocument();
});

test('an unsure entry says so, and can be given another food, numbers, or removed', async () => {
  store.entries = [entry({ id: 7, food: 'mushrooms', amount: '', source: 'guess', matched: 'Mushrooms, morel, raw', numbers: numbers(31, 5.1) }), entry({ id: 8, food: 'protein bar', amount: '1', source: 'none', matched: '', numbers: numbers(0, 0), meal: 'snack' })];
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  await screen.findByText('mushrooms');
  expect(screen.getByText('Check this: counted as "Mushrooms, morel, raw"')).toBeInTheDocument();
  expect(screen.getByText('no numbers yet')).toBeInTheDocument();

  fireEvent.click(screen.getByText('mushrooms'));
  fireEvent.click(screen.getByText('Not the right food?'));
  fireEvent.click(await screen.findByText('Mushrooms, white, raw'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_update', { memoryId: 7, change: { fdc_id: 1, amount: '' } }));

  // Numbers typed from the package.
  fireEvent.click(await screen.findByText('1 protein bar'));
  fireEvent.change(screen.getByLabelText('Calories of this entry'), { target: { value: '200' } });
  fireEvent.change(screen.getByLabelText('Carbs of this entry'), { target: { value: '5' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_update', { memoryId: 8, change: { kcal: 200, carbs: 5, protein: 0, fat: 0, amount: undefined } }));
  await screen.findByText('200 kcal · 5 g carbs');

  fireEvent.click(screen.getByText('1 protein bar'));
  fireEvent.click(screen.getByText('Remove from the log'));
  await waitFor(() => expect(screen.queryByText('1 protein bar')).not.toBeInTheDocument());
});

test('goals are set in the window and saved as the kit answers', async () => {
  const onChanged = jest.fn();
  render(<DietModal kit={kit} userId="u" kitchenOn onChanged={onChanged} onClose={() => {}} />);
  await screen.findByText(/Nothing logged for today/);
  fireEvent.click(screen.getByText('Change goals'));
  fireEvent.change(screen.getByLabelText('Way of eating'), { target: { value: 'keto' } });
  fireEvent.change(screen.getByLabelText('Calories goal'), { target: { value: '2500' } });
  fireEvent.change(screen.getByLabelText('Carbs (g) goal'), { target: { value: '25' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save goals' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('set_kit_enabled', { kitId: 'diet', enabled: true, answers: { diet: 'keto', kcal: '2500', carbs: '25' } }));
  await waitFor(() => expect(onChanged).toHaveBeenCalled());
  await screen.findByText(/keto · 2,500 kcal · 25 g net carbs/);
});

test('the arrows move through the days and a day of the week strip opens it', async () => {
  const d = new Date(); d.setDate(d.getDate() - 1); const yesterday = localDay(d);
  store.entries = [entry({ day: yesterday, food: 'ribeye', amount: '8 oz', meal: 'dinner', numbers: numbers(620, 0, 55, 44) })];
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  await screen.findByText(/Nothing logged for today/);
  expect(screen.getByLabelText('The day after')).toBeDisabled();
  fireEvent.click(screen.getByLabelText('The day before'));
  await screen.findByText('8 oz ribeye');
  expect(screen.getByTestId('subtitle')).toHaveTextContent('Yesterday: 620 kcal');
  fireEvent.click(screen.getByLabelText('The day after'));
  await screen.findByText(/Nothing logged for today/);
  fireEvent.click(screen.getByLabelText(/^Yesterday: 620 kcal/));
  await screen.findByText('8 oz ribeye');
});

test('online lookup is off until ticked, says what it sends, and a product picked is put on the entry', async () => {
  store.entries = [entry({ id: 7, food: 'hormel chili', amount: '', meal: 'lunch', source: 'none', matched: '', fdc_id: null, numbers: numbers(0, 0) })];
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  fireEvent.click(await screen.findByText('hormel chili'));
  const box = screen.getByRole('checkbox', { name: 'Look up packaged foods online' });
  expect(box).not.toBeChecked();
  expect(screen.getByText(/Off, the food log sends nothing off this device/)).toBeInTheDocument();
  expect(screen.getByText(/A lookup sends the food's name or its barcode number and, as every\s+internet request does, your internet address/)).toBeInTheDocument();
  expect(screen.getByText(/turn on a VPN first/)).toBeInTheDocument();
  expect(screen.queryByText('Look up online')).not.toBeInTheDocument();          // no way to send anything while it is off
  expect(store.calls.some(([c]) => c.startsWith('diet_online'))).toBe(false);

  fireEvent.click(box);
  await waitFor(() => expect(store.answers.online).toBe('yes'));
  await screen.findByText(/Packaged food numbers come from Open Food Facts, under the Open Database License/);
  fireEvent.click(await screen.findByText('Look up online'));
  expect(screen.getByLabelText('Name or barcode number to look up')).toHaveValue('hormel chili');
  expect(store.calls.some(([c]) => c === 'diet_online_search')).toBe(false);     // typing or opening sends nothing; Search does
  fireEvent.click(screen.getByText('Search'));
  fireEvent.click(await screen.findByText('Hormel Chili with Beans'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_online_apply', { memoryId: 7, product: expect.objectContaining({ code: '0037600223188' }) }));
  expect(await screen.findByText('Looked up online as Hormel Chili with Beans, 247 g. If that is not what you ate, tap to pick another.')).toBeInTheDocument();
  fireEvent.click(screen.getByText('hormel chili'));
  expect(screen.getByText('Forget it for this food')).toBeInTheDocument();
});

test('on the phone a scanned barcode is looked up, shown, and added by servings', async () => {
  store.answers = { online: 'yes' };
  window.AndroidBarcode = { scan: () => window.__scanResolve('0037600223188') };
  try {
    render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn onClose={() => {}} />);
    fireEvent.click(await screen.findByRole('button', { name: /Scan a barcode/ }));
    await screen.findByText('Hormel Chili with Beans');
    expect(mockInvoke).toHaveBeenCalledWith('diet_online_search', { text: '0037600223188' });
    expect(screen.getByText(/One serving, 1 serving \(247 g\): 270 kcal, 31\.1 g carbs\. Compare with the label\./)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('How much of the scanned food'), { target: { value: '2' } });
    fireEvent.click(screen.getByText('Add to the log'));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_log_product', expect.objectContaining({ userId: 'u', amount: '2', product: expect.objectContaining({ code: '0037600223188' }) })));
    await screen.findByText('2 Hormel Chili with Beans');
  } finally { delete window.AndroidBarcode; }
});

test('no scan button on a computer, or with the lookup off', async () => {
  store.answers = { online: 'yes' };
  const { unmount } = render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn onClose={() => {}} />);
  await screen.findByText(/Packaged food numbers come from Open Food Facts/);
  expect(screen.queryByRole('button', { name: /Scan a barcode/ })).not.toBeInTheDocument();
  unmount();
  store.answers = {};
  window.AndroidBarcode = { scan: () => {} };
  try {
    render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
    await screen.findByText(/Off, the food log sends nothing off this device/);
    expect(screen.queryByRole('button', { name: /Scan a barcode/ })).not.toBeInTheDocument();
  } finally { delete window.AndroidBarcode; }
});

test('a barcode number typed into the add box is looked up, not logged as a food', async () => {
  store.answers = { online: 'yes' };
  const notify = jest.fn();
  const { unmount } = render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn notify={notify} onClose={() => {}} />);
  const box = await screen.findByLabelText('What did you eat?');
  fireEvent.change(box, { target: { value: '0 29000 02077 1' } });
  fireEvent.click(screen.getByText('Add'));
  await screen.findByText('Barcode 029000020771');
  expect(mockInvoke).toHaveBeenCalledWith('diet_online_search', { text: '029000020771' });
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_log', expect.anything());
  unmount();
  // With the lookup off it says what to tick, and still logs nothing.
  store.answers = {}; mockInvoke.mockClear();
  render(<DietModal kit={kit} userId="u" kitchenOn notify={notify} onClose={() => {}} />);
  fireEvent.change(await screen.findByLabelText('What did you eat?'), { target: { value: '029000020771' } });
  fireEvent.click(screen.getByText('Add'));
  await waitFor(() => expect(notify).toHaveBeenCalledWith(expect.stringContaining('number under a barcode')));
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_log', expect.anything());
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_online_search', expect.anything());
});

test('a food with no brand named says products match, and a tap opens them to choose', async () => {
  store.answers = { online: 'yes' };
  store.entries = [entry({ id: 7, food: 'bone broth', amount: '1 cup', source: 'none', matched: '', numbers: numbers(0, 0), choices: 7 })];
  render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn onClose={() => {}} />);
  fireEvent.click(await screen.findByText('Several products online match. Tap to choose.'));
  fireEvent.click(screen.getByText('1 cup bone broth'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_online_search', { text: 'bone broth' }));
  fireEvent.click(await screen.findByText('Hormel Chili with Beans'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_online_apply', expect.objectContaining({ memoryId: 7 })));
});

test('with the lookup off an entry without numbers offers it, says what it sends, and turns it on', async () => {
  store.entries = [entry({ id: 8, food: 'bone broth', amount: '1 cup', source: 'none', matched: '', numbers: numbers(0, 0) })];
  function Host() {
    const [k, setK] = React.useState(kit);
    return <DietModal kit={k} userId="u" kitchenOn onClose={() => {}} onChanged={() => setK({ ...kit, answers: store.answers })} />;
  }
  render(<Host />);
  fireEvent.click(await screen.findByText('Look this up online?'));
  expect(screen.getByText(/A lookup sends the food's name or barcode number and, as every internet request does, your internet address\. Nothing else is sent/)).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_online_search', expect.anything());   // nothing is sent by asking
  fireEvent.click(screen.getByText('Turn it on and look up bone broth'));
  await waitFor(() => expect(store.answers.online).toBe('yes'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_online_search', { text: 'bone broth' }));
  await screen.findByText('Hormel Chili with Beans');
});

test('My foods lists what is kept and forgets one; forgetting on an entry names the entry', async () => {
  store.own = [
    { id: 31, key: 'broccoli', food: 'broccoli', fdc_id: null, amount: '1 cup', grams: 91, numbers: numbers(31, 3), label: '', serving_g: 0 },
    { id: 32, key: 'beef campbell stew', food: "Campbell's beef stew", fdc_id: null, amount: '', grams: 100, numbers: numbers(68, 7.7), label: "Open Food Facts: Campbell's slow kettle soup beef stew", serving_g: 440 },
  ];
  store.entries = [entry({ id: 9, food: 'broccoli', amount: '1 cup', source: 'stated', matched: 'your numbers', numbers: numbers(31, 3) })];
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  fireEvent.click(await screen.findByText('Show what is kept'));
  await screen.findByText('Your numbers for 1 cup: 31 kcal, 3 g carbs');
  expect(screen.getByText("Looked up online: Campbell's slow kettle soup beef stew, 68 kcal in 100 g")).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText("Forget what is kept for Campbell's beef stew"));
  await waitFor(() => expect(screen.queryByText(/slow kettle/)).not.toBeInTheDocument());
  // On an entry, the forgetting is told which entry, so that entry goes back to the table too.
  fireEvent.click(screen.getByText('1 cup broccoli'));
  fireEvent.click(screen.getByText('Forget my numbers for this food'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_forget_own', { userId: 'u', food: 'broccoli', memoryId: 9 }));
});

test('Progress shows the days, takes a weight only when given one, and saves the log as a file', async () => {
  store.answers = { kcal: '2000', carbs: '30', diet: 'keto' };
  const day = (n) => { const d = new Date(`${localDay()}T12:00:00`); d.setDate(d.getDate() - n); return localDay(d); };
  store.progress = [[day(2), numbers(1800, 40, 90, 100, 10), 4], [day(1), numbers(0, 0), 0], [day(0), numbers(2200, 30, 110, 120, 10), 5]];
  store.weights = [{ id: 60, day: day(9), value: 190, unit: 'lb' }];
  render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn onClose={() => {}} />);
  fireEvent.click(await screen.findByText(/Progress: thirty days/));
  // The empty day is left out of the averages: (1800 + 2200) / 2, and net carbs (30 + 20) / 2.
  await screen.findByText('2,000 kcal');
  expect(screen.getByText('25 g net carbs')).toBeInTheDocument();
  expect(screen.getByText(/This part is optional, and nothing here will ask you for it/)).toBeInTheDocument();
  expect(screen.queryByRole('img')).not.toBeInTheDocument();          // one weight draws no line
  fireEvent.change(screen.getByLabelText('Weight today'), { target: { value: '186.5' } });
  fireEvent.click(screen.getByText('Save'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_weight_set', { userId: 'u', day: localDay(), value: 186.5, unit: 'lb' }));
  await screen.findByRole('img', { name: 'Weight from 190 to 186.5 lb' });
  expect(screen.getByText(/3\.5 lb down\./)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Save the log as a file'));
  await screen.findByText('food-log-2026-11-07-to-2026-12-06.csv');
  expect(screen.getByText(/in the Zynkbot folder of your Documents/)).toBeInTheDocument();
});

test('an entry moves to another meal from its panel', async () => {
  store.entries = [entry({ meal: 'snack' })];
  render(<DietModal kit={kit} userId="u" kitchenOn={false} onClose={() => {}} />);
  fireEvent.click(await screen.findByText('2 eggs'));
  const pick = await screen.findByLabelText('Meal of this entry');
  expect(pick).toHaveValue('snack');
  fireEvent.change(pick, { target: { value: 'breakfast' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(store.entries[0].meal).toBe('breakfast'));
  const sent = store.calls.find(([c]) => c === 'diet_update');
  expect(sent[1]).toEqual({ memoryId: 1, change: { meal: 'breakfast' } });
});

test('a food is kept as a favorite, stays when its entry goes, and logs again with one tap', async () => {
  store.entries = [entry({ meal: 'snack' })];
  const notify = jest.fn();
  render(<DietModal kit={kit} userId="u" kitchenOn={false} onClose={() => {}} notify={notify} />);
  await screen.findByText('2 eggs');
  expect(screen.queryByText(/Favorites \(/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('2 eggs'));
  fireEvent.click(await screen.findByRole('button', { name: /Add to favorites/ }));
  const favorites = await screen.findByRole('button', { name: /Favorites \(1\)/ });
  expect(favorites).toHaveAttribute('aria-expanded', 'false');
  fireEvent.click(favorites);
  expect(notify).toHaveBeenCalledWith(expect.stringMatching(/stays there if you remove this entry/));
  expect(screen.getByText(/In your favorites/)).toBeInTheDocument();
  // The entry goes; the favorite stays and logs the food again.
  fireEvent.click(screen.getByRole('button', { name: 'Remove from the log' }));
  await waitFor(() => expect(store.entries).toHaveLength(0));
  fireEvent.click(await screen.findByRole('button', { name: 'Log eggs' }));
  await waitFor(() => expect(store.entries).toHaveLength(1));
  expect(store.calls.find(([c]) => c === 'diet_favorite_log')[1]).toEqual({ userId: 'u', memoryId: 200, meal: null, day: localDay() });
  // Forgetting takes the row, and with none left the list, away.
  fireEvent.click(screen.getByRole('button', { name: 'Take eggs out of your favorites' }));
  await waitFor(() => expect(screen.queryByText(/Favorites \(/)).not.toBeInTheDocument());
});

// KI-156 (Matt, 2026-12-09): what the table is not sure of is estimated by the cloud model
// that is chosen, so the window says which one that is, and an estimated entry says what it is.
test('the box tells the app which model is chosen, and an estimate is shown as one', async () => {
  store.entries = [entry({ id: 7, food: "Applebee's fish and chips", amount: '1', meal: 'dinner', grams: 0, numbers: numbers(1180, 101, 44, 66, 8), matched: 'estimate by Claude: battered cod and fries, a restaurant portion', fdc_id: null, source: 'stated' })];
  render(<DietModal kit={kit} userId="u" kitchenOn={false} backend="anthropic" onClose={() => {}} />);
  expect(await screen.findByText('An estimate by Claude: battered cod and fries, a restaurant portion. Tap to change it or keep it.')).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('What did you eat?'), { target: { value: 'pad thai' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_log', { userId: 'u', text: 'pad thai', meal: null, day: localDay(), backend: 'anthropic' }));
});

// KI-162 (Matt, 2026-12-09: "go ahead and get the cloud estimate even when a packaged
// product shares its name"): the estimate is shown as one, and the products stay on offer.
test('an estimate with products online says so, and a tap opens them to use a label in its place', async () => {
  store.answers = { online: 'yes' };
  store.entries = [
    entry({ id: 7, food: 'grilled salmon rice bowl', amount: '1', meal: 'lunch', grams: 0, numbers: numbers(620, 70, 38, 22, 4), matched: 'estimate by Claude: salmon over white rice with vegetables', fdc_id: null, source: 'stated', choices: 1 }),
    entry({ id: 8, food: 'brisket hash', amount: '1', meal: 'lunch', grams: 0, numbers: numbers(540, 30, 30, 32, 3), matched: 'estimate by Claude: brisket, potatoes and onions', fdc_id: null, source: 'stated' }),
  ];
  render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn={false} backend="anthropic" onClose={() => {}} />);
  expect(await screen.findByText('An estimate by Claude: salmon over white rice with vegetables. Tap to change it or keep it.')).toBeInTheDocument();
  // Said once, for the entry that has products to offer and not for the one that has none.
  expect(screen.getAllByText("One product online also matches. Tap to use a label's numbers instead.")).toHaveLength(1);
  // An estimate with nothing online opens without asking anyone.
  fireEvent.click(screen.getByText('1 brisket hash'));
  expect(screen.getByText(/An estimate is used for this entry only\. If the numbers look right, tap Save/)).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_online_search', expect.anything());
  // The one with products shows them at once, beside the way to keep the estimate.
  fireEvent.click(screen.getByText('1 grilled salmon rice bowl'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_online_search', { text: 'grilled salmon rice bowl' }));
  expect(screen.getByText(/An estimate is used for this entry only\. If the numbers look right, tap Save/)).toBeInTheDocument();
  fireEvent.click(await screen.findByText('Hormel Chili with Beans'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_online_apply', expect.objectContaining({ memoryId: 7 })));
});

test('with the lookup off an estimate does not offer products, and nothing is sent by opening it', async () => {
  store.entries = [entry({ id: 7, food: 'grilled salmon rice bowl', amount: '1', meal: 'lunch', grams: 0, numbers: numbers(620, 70, 38, 22, 4), matched: 'estimate by Claude: salmon over white rice with vegetables', fdc_id: null, source: 'stated', choices: 1 })];
  render(<DietModal kit={kit} userId="u" kitchenOn={false} backend="anthropic" onClose={() => {}} />);
  await screen.findByText('An estimate by Claude: salmon over white rice with vegetables. Tap to change it or keep it.');
  expect(screen.queryByText(/online also match/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('1 grilled salmon rice bowl'));
  expect(screen.getByText(/An estimate is used for this entry only\. If the numbers look right, tap Save/)).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_online_search', expect.anything());
});

// Matt, 2026-12-09: with the phone's own model a dish the table only guessed at is logged
// with empty numbers, "saying that it's logged with empty numbers and needs to be filled out".
test('an entry with no numbers says so by the list, and that the day is short by it', async () => {
  store.answers = { diet: 'keto', kcal: '2500', carbs: '25' };
  store.entries = [entry(), entry({ id: 7, food: "Applebee's fish and chips", amount: '1', meal: 'dinner', grams: 0, numbers: numbers(0, 0), matched: '', fdc_id: null, source: 'none' })];
  const { rerender } = render(<DietModal kit={{ ...kit, answers: store.answers }} userId="u" kitchenOn={false} onClose={() => {}} />);
  expect(await screen.findByText("Applebee's fish and chips has no numbers yet, so the day's totals leave it out. Tap it to fill them in.")).toBeInTheDocument();
  expect(screen.getByText('no numbers yet')).toBeInTheDocument();
  // Typed in, the entry counts and the line goes.
  fireEvent.click(screen.getByText("1 Applebee's fish and chips"));
  fireEvent.change(screen.getByLabelText('Calories of this entry'), { target: { value: '1180' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(screen.queryByText(/has no numbers yet/)).not.toBeInTheDocument());
  // Several at once are counted, not named one by one.
  store.entries = [entry({ id: 7, food: 'fish and chips', source: 'none', numbers: numbers(0, 0), matched: '' }), entry({ id: 8, food: 'pad thai', source: 'none', numbers: numbers(0, 0), matched: '' })];
  rerender(<DietModal kit={{ ...kit, answers: store.answers }} userId="u2" kitchenOn={false} onClose={() => {}} />);
  expect(await screen.findByText("2 entries have no numbers yet, so the day's totals leave them out. Tap each one to fill them in.")).toBeInTheDocument();
});

// Matt, 2026-12-09: "if the user goes in and looks at it, they should be able to save it if
// it's correct. Just the same way that if they alter it and hit save, it would save it."
// Matt, 2026-12-18: he opened an estimate and pressed Save, and it was an estimate still. The
// way to keep it was three colored words in a sentence. Save is the way now.
test('an estimate that looks right is kept as the numbers for that food, by Save', async () => {
  store.entries = [
    entry({ id: 7, food: "Applebee's fish and chips", amount: '1', meal: 'dinner', grams: 0, numbers: numbers(1180, 101, 44, 66, 8), matched: 'estimate by Claude: battered cod and fries, a restaurant portion', fdc_id: null, source: 'stated' }),
    entry(),
  ];
  const notify = jest.fn();
  render(<DietModal kit={kit} userId="u" kitchenOn={false} backend="anthropic" onClose={() => {}} notify={notify} />);
  // An entry from the food table has nothing to keep.
  fireEvent.click(await screen.findByText('2 eggs'));
  expect(screen.queryByText(/An estimate is used for this entry only/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByText("1 Applebee's fish and chips"));
  expect(screen.getByText(/An estimate is used for this entry only/)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Keep these numbers' })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  // The entry's own numbers, fiber included, exactly as they stand.
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_update', { memoryId: 7, change: { kcal: 1180, carbs: 101, protein: 44, fat: 66, fiber: 8 } }));
  await waitFor(() => expect(notify).toHaveBeenCalledWith("Kept. These numbers are used each time you log Applebee's fish and chips."));
});

test('Save on an estimate moved to another meal keeps the numbers and moves it, in one change', async () => {
  store.entries = [entry({ id: 7, food: "Applebee's fish and chips", amount: '1', meal: 'dinner', grams: 0, numbers: numbers(1180, 101, 44, 66, 8), matched: 'estimate by Claude: battered cod and fries, a restaurant portion', fdc_id: null, source: 'stated' })];
  render(<DietModal kit={kit} userId="u" kitchenOn={false} backend="anthropic" onClose={() => {}} />);
  fireEvent.click(await screen.findByText("1 Applebee's fish and chips"));
  fireEvent.change(screen.getByLabelText('Meal of this entry'), { target: { value: 'lunch' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_update', { memoryId: 7, change: { kcal: 1180, carbs: 101, protein: 44, fat: 66, fiber: 8, meal: 'lunch' } }));
});

test('Save on a food from the table, left as it stands, changes nothing', async () => {
  store.entries = [entry()];
  render(<DietModal kit={kit} userId="u" kitchenOn={false} onClose={() => {}} />);
  fireEvent.click(await screen.findByText('2 eggs'));
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_update', expect.anything());
});

// Matt, 2026-12-09: "would it be better just to have it grayed out and say the phone's model
// is not advanced enough? You need an API call or enter manually". With no cloud model that
// has a key the button cannot be pressed and says why; the numbers can still be typed in.
test('with no cloud model to ask, the estimate button is grey and says what to do instead', async () => {
  store.estimateModel = null;
  store.entries = [entry({ id: 7, food: 'fish and chips', amount: '1', meal: 'dinner', grams: 0, numbers: numbers(0, 0), matched: '', fdc_id: null, source: 'none' })];
  const asked = jest.fn();
  window.addEventListener('zynk-diet-estimate', asked);
  render(<DietModal kit={kit} userId="u" kitchenOn={false} onClose={() => {}} backend="/models/Sophro-4B-Q4_K_M.gguf" />);
  fireEvent.click(await screen.findByText('1 fish and chips'));
  const button = await screen.findByRole('button', { name: 'Ask a cloud model for an estimate' });
  await waitFor(() => expect(button).toBeDisabled());
  expect(screen.getByText(NO_ESTIMATE_NOTE)).toBeInTheDocument();
  expect(NO_ESTIMATE_NOTE).toContain('type the numbers in below');
  fireEvent.click(button);
  expect(asked).not.toHaveBeenCalled();
  expect(store.calls.find(([c]) => c === 'diet_estimate_model')[1]).toEqual({ backend: '/models/Sophro-4B-Q4_K_M.gguf' });
  // The numbers are still there to be typed in.
  expect(screen.getByLabelText('Calories of this entry')).toBeInTheDocument();
  window.removeEventListener('zynk-diet-estimate', asked);
  store.estimateModel = undefined;
});

test('with a cloud model to ask, the estimate button is live and says nothing more', async () => {
  store.entries = [entry({ id: 7, food: 'fish and chips', amount: '1', meal: 'dinner', grams: 0, numbers: numbers(0, 0), matched: '', fdc_id: null, source: 'none' })];
  const asked = jest.fn();
  window.addEventListener('zynk-diet-estimate', asked);
  render(<DietModal kit={kit} userId="u" kitchenOn={false} onClose={() => {}} backend="anthropic" />);
  fireEvent.click(await screen.findByText('1 fish and chips'));
  const button = await screen.findByRole('button', { name: 'Ask a cloud model for an estimate' });
  await waitFor(() => expect(store.calls.some(([c]) => c === 'diet_estimate_model')).toBe(true));
  expect(button).not.toBeDisabled();
  expect(screen.queryByText(NO_ESTIMATE_NOTE)).not.toBeInTheDocument();
  fireEvent.click(button);
  expect(asked).toHaveBeenCalledTimes(1);
  window.removeEventListener('zynk-diet-estimate', asked);
});

// Matt, 2026-12-27: "It should be a conversation window since that's what we're going to be
// using it for now ... you should be able to see a whole sentence in it. It should also have
// the copy and clear buttons a conversation window does."
test('the add box holds several lines, and has Copy and Clear while there is text in it', async () => {
  render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
  const box = await screen.findByLabelText('What did you eat?');
  expect(box.tagName).toBe('TEXTAREA');
  expect(screen.queryByTitle('Copy the text in the box')).not.toBeInTheDocument();
  expect(screen.queryByTitle('Clear the text in the box')).not.toBeInTheDocument();
  fireEvent.change(box, { target: { value: 'I had two eggs and a cup of rice for breakfast' } });
  const writeText = jest.fn(async () => {});
  Object.assign(navigator, { clipboard: { writeText } });
  fireEvent.click(screen.getByTitle('Copy the text in the box'));
  await screen.findByText('✓ Copied');
  expect(writeText).toHaveBeenCalledWith('I had two eggs and a cup of rice for breakfast');
  fireEvent.click(screen.getByTitle('Clear the text in the box'));
  expect(box.value).toBe('');
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_log', expect.anything());
});

// The same message: "And if you're dictating and you hit send, it should automatically send it."
test('Add while the mic is on ends the recording and logs what was said, after what was typed', async () => {
  mockVoice.recording = true; mockVoice.said = 'A cup of rice.';
  window.__dictationActive = true;
  try {
    render(<DietModal kit={kit} userId="u" kitchenOn onClose={() => {}} />);
    const box = await screen.findByLabelText('What did you eat?');
    expect(screen.getByRole('button', { name: 'Add' })).toBeDisabled();
    act(() => { window.dispatchEvent(new CustomEvent('zynkbot:dictation', { detail: { active: true } })); });
    // Nothing is typed yet, and Add can be pressed all the same: the words are still in the recording.
    expect(screen.getByRole('button', { name: 'Add' })).not.toBeDisabled();
    fireEvent.change(box, { target: { value: '2 eggs and' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add' }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_log', expect.objectContaining({ text: '2 eggs and A cup of rice' })));
    expect(window.__dictationActive).toBe(false);
    await waitFor(() => expect(box.value).toBe(''));
  } finally { mockVoice.recording = false; mockVoice.said = ''; window.__dictationActive = false; }
});
