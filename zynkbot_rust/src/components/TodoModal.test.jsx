import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import TodoModal from './TodoModal';
import { localDay } from './GroceryListModal';

// The Tauri bridge as the window sees it: a small list in memory.
const store = { items: [], calls: [] };
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  store.calls.push([cmd, args]);
  if (cmd === 'kit_items') return store.items;
  if (cmd === 'kit_add_item') { store.items = [{ id: 10 + store.items.length, name: args.name, state: 'needed', section: 'other', bought_count: 0, created_at: '2026-12-06 10:00:00' }, ...store.items]; return 1; }
  if (cmd === 'kit_set_item_state') { store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, state: args.state, last_bought: args.state === 'bought' ? localDay() : i.last_bought } : i)); return null; }
  if (cmd === 'kit_remove_item') { store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, state: 'removed', updated_at: new Date().toISOString().slice(0, 19).replace('T', ' ') } : i)); return null; }
  if (cmd === 'todo_clear_time') { store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, due: null, repeat: null } : i)); return null; }
  if (cmd === 'todo_not_repeated_note') return /every three months/.test(args.name) ? 'I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. This one is on the list with no reminder.' : null;
  if (cmd === 'todo_save_reminder') {
    const f = args.form;
    const row = { name: f.name, due: f.at, repeat: f.repeat ? `rule ${f.repeat}` : null, repeat_rule: f.repeat, note: f.note, say: f.say };
    if (args.memoryId) store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, ...row } : i));
    else store.items = [{ id: 50 + store.items.length, state: 'needed', section: 'other', bought_count: 0, created_at: '2026-12-10 10:00:00', ...row }, ...store.items];
    return args.memoryId || 50;
  }
  if (cmd === 'kit_forget_item') { store.items = store.items.filter((i) => i.id !== args.memoryId); return null; }
  throw new Error('unexpected ' + cmd);
};
beforeEach(() => { mockInvoke.mockImplementation(bridge); store.items = []; store.calls = []; });
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('./ControlsPage', () => ({ children, title, subtitle }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), R.createElement('div', { 'data-testid': 'subtitle' }, subtitle), children);
});

const kit = { id: 'todo', name: 'To-do', icon: '✅' };
const task = (over) => ({ id: 1, name: 'Call the dentist', state: 'needed', section: 'other', bought_count: 0, created_at: '2026-12-06 09:00:00', ...over });

test('a task is added, ticked done, put back, and the count follows', async () => {
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  expect(await screen.findByText(/The list is empty/)).toBeInTheDocument();
  expect(screen.getByTestId('subtitle')).toHaveTextContent('Nothing to do');
  fireEvent.change(screen.getByLabelText('Something to do'), { target: { value: 'Renew my passport' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add' }));
  await screen.findByText('Renew my passport');
  expect(store.calls.find(([c]) => c === 'kit_add_item')[1]).toEqual({ kitId: 'todo', userId: 'u', name: 'Renew my passport', section: null, quantity: null });
  expect(screen.getByTestId('subtitle')).toHaveTextContent('1 thing to do');
  fireEvent.click(screen.getByLabelText('Done: Renew my passport'));
  await screen.findByText('Everything is done.');
  expect(store.items[0].state).toBe('bought');
  expect(screen.getByText(/· today/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Put "Renew my passport" back on the list' }));
  await waitFor(() => expect(store.items[0].state).toBe('needed'));
});

test('a task taken off is kept to put back, and Clear done forgets what is done', async () => {
  store.items = [task(), task({ id: 2, name: 'Pay the water bill', state: 'bought', last_bought: localDay() }), task({ id: 3, name: 'Old thing', state: 'bought', last_bought: '2026-11-01' })];
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Call the dentist');
  fireEvent.click(screen.getByRole('button', { name: 'Take "Call the dentist" off the list' }));
  await screen.findByText('Taken off the list');
  expect(store.items.find((i) => i.id === 1).state).toBe('removed');
  fireEvent.click(screen.getByRole('button', { name: 'Clear done' }));
  await waitFor(() => expect(store.items.map((i) => i.id)).toEqual([1]));
  expect(screen.queryByText('Pay the water bill')).not.toBeInTheDocument();
});

// The same for a task taken off on another device: its date comes as "…T…+00:00" (see
// utils/storedTime.js). Before 2026-12-17 it was never offered here.
test('a task taken off on another device is kept to put back as well, for a week', async () => {
  const fromAnotherDevice = (ms) => new Date(ms).toISOString().slice(0, 19) + '+00:00';
  store.items = [
    task({ state: 'removed', updated_at: fromAnotherDevice(Date.now() - 3600000) }),
    task({ id: 2, name: 'Old thing', state: 'removed', updated_at: fromAnotherDevice(Date.now() - 8 * 86400000) }),
  ];
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Taken off the list');
  expect(screen.getByRole('button', { name: 'Forget "Call the dentist"' })).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Forget "Old thing"' })).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('Put back'));
  await waitFor(() => expect(store.items.find((i) => i.id === 1).state).toBe('needed'));
});

test('a task with a time shows it, and the time can be cleared without losing the task', async () => {
  const inAnHour = Math.floor(Date.now() / 1000) + 3600;
  store.items = [task({ id: 3, name: 'Walk', due: inAnHour }), task({ id: 4, name: 'Renew my passport' })];
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Walk');
  // The clock time is the device's own way of writing it; "today" or "tomorrow" follows.
  expect(screen.getByText(/(today|tomorrow)/)).toBeInTheDocument();
  expect(screen.queryByLabelText('Clear the time of "Renew my passport"')).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Clear the time of "Walk"'));
  await waitFor(() => expect(screen.queryByText(/(today|tomorrow)/)).not.toBeInTheDocument());
  expect(store.calls.find(([c]) => c === 'todo_clear_time')[1]).toEqual({ memoryId: 3 });
  expect(screen.getByText('Walk')).toBeInTheDocument();
});

// A task that comes back (2026-12-09): made by words ("write the blog post every Friday at
// nine"), so the window only shows it. Rust says how often in `repeat`; ticked, it is
// `bought` with `repeat` until its next ring.
test('a task that repeats says how often, and ticking it moves it to "Comes back", not to "Done"', async () => {
  const friday = Math.floor(Date.now() / 1000) + 3 * 86400;
  store.items = [task({ id: 5, name: 'Write the blog post', due: friday, repeat: 'every Friday at 9:00 AM' }), task({ id: 6, name: 'Walk', due: friday })];
  // The bridge's tick is Rust's: the row stays, done for now, with its next time.
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Write the blog post');
  expect(screen.getByText(/every Friday at 9:00 AM/)).toBeInTheDocument();
  // One way to end it, and no "Clear time" beside a repeat.
  expect(screen.getByLabelText('Stop repeating "Write the blog post"')).toBeInTheDocument();
  expect(screen.queryByLabelText('Clear the time of "Write the blog post"')).not.toBeInTheDocument();
  expect(screen.getByLabelText('Clear the time of "Walk"')).toBeInTheDocument();
  expect(screen.queryByText('Comes back')).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Done: Write the blog post'));
  await screen.findByText('Comes back');
  expect(store.calls.find(([c]) => c === 'kit_set_item_state')[1]).toEqual({ memoryId: 5, state: 'bought' });
  expect(screen.queryByText('Done')).not.toBeInTheDocument();
  expect(screen.getByText(/every Friday at 9:00 AM/)).toBeInTheDocument();
  expect(screen.queryByLabelText('Done: Write the blog post')).not.toBeInTheDocument();
  expect(screen.getByTestId('subtitle')).toHaveTextContent('1 thing to do');
});

test('"Clear done" leaves a task that is waiting to come back, and it can be put back or taken off', async () => {
  const friday = Math.floor(Date.now() / 1000) + 3 * 86400;
  store.items = [
    task({ id: 5, name: 'Write the blog post', state: 'bought', last_bought: localDay(), due: friday, repeat: 'every Friday at 9:00 AM' }),
    task({ id: 7, name: 'Pay the water bill', state: 'bought', last_bought: localDay() }),
  ];
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Comes back');
  expect(screen.getByText('Everything is done.')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Clear done' }));
  await waitFor(() => expect(store.items.map((i) => i.id)).toEqual([5]));
  expect(screen.getByText('Write the blog post')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Put "Write the blog post" back on the list' }));
  await waitFor(() => expect(store.items[0].state).toBe('needed'));
  await screen.findByLabelText('Done: Write the blog post');
  fireEvent.click(screen.getByLabelText('Stop repeating "Write the blog post"'));
  await waitFor(() => expect(screen.queryByText(/every Friday/)).not.toBeInTheDocument());
  expect(store.calls.find(([c]) => c === 'todo_clear_time')[1]).toEqual({ memoryId: 5 });
  expect(screen.getByText('Write the blog post')).toBeInTheDocument();
});

test('a ticked task that repeats is looked for again at its next ring', async () => {
  jest.useFakeTimers();
  try {
    const soon = Math.floor(Date.now() / 1000) + 60;
    store.items = [task({ id: 5, name: 'Stretch', state: 'bought', last_bought: localDay(), due: soon, repeat: 'every day at 9:00 AM' })];
    render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
    await screen.findByText('Comes back');
    const asked = () => store.calls.filter(([c]) => c === 'kit_items').length;
    const before = asked();
    // Rust shows it on the list again from that moment, with nothing written.
    store.items = [task({ id: 5, name: 'Stretch', state: 'needed', due: soon + 86400, repeat: 'every day at 9:00 AM' })];
    await React.act(async () => { jest.advanceTimersByTime(62000); });
    await waitFor(() => expect(asked()).toBeGreaterThan(before));
    await screen.findByLabelText('Done: Stretch');
    expect(screen.queryByText('Comes back')).not.toBeInTheDocument();
  } finally { jest.useRealTimers(); }
});

test('a task typed with a repeat the app does not do is added, and the window says there is no reminder', async () => {
  const said = [];
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} notify={(m) => said.push(m)} />);
  await screen.findByText(/The list is empty/);
  fireEvent.change(screen.getByLabelText('Something to do'), { target: { value: 'Do the books every three months on the 1st at 9' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add' }));
  await screen.findByText('Do the books every three months on the 1st at 9');
  await waitFor(() => expect(said).toEqual(['I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. This one is on the list with no reminder.']));
  // An ordinary task says nothing.
  fireEvent.change(screen.getByLabelText('Something to do'), { target: { value: 'Renew my passport' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add' }));
  await screen.findByText('Renew my passport');
  await waitFor(() => expect(store.calls.filter(([c]) => c === 'todo_not_repeated_note').length).toBe(2));
  expect(said.length).toBe(1);
});

test('"New reminder" opens the form: a day, a time, every week on chosen days, notes and a spoken line are handed over', async () => {
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText(/The list is empty/);
  fireEvent.click(screen.getByRole('button', { name: /New reminder/ }));
  // Saved with no name: the form says so and nothing is sent.
  fireEvent.click(screen.getByRole('button', { name: 'Save reminder' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('Give the reminder a name.');
  fireEvent.change(screen.getByLabelText('What to be reminded of'), { target: { value: 'Take the bins out' } });
  fireEvent.change(screen.getByLabelText('Day'), { target: { value: '2031-03-05' } });   // a Wednesday
  fireEvent.change(screen.getByLabelText('Time'), { target: { value: '18:30' } });
  fireEvent.change(screen.getByLabelText('Repeat'), { target: { value: 'weekly' } });
  // The day of the date is chosen to begin with; Sunday is added.
  expect(screen.getByRole('button', { name: 'Wednesday' })).toHaveAttribute('aria-pressed', 'true');
  fireEvent.click(screen.getByRole('button', { name: 'Sunday' }));
  fireEvent.change(screen.getByLabelText('Notes'), { target: { value: 'Green bin this week' } });
  fireEvent.change(screen.getByLabelText('What it says aloud when it rings'), { target: { value: 'Bins, before the truck comes' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save reminder' }));
  await screen.findByText('Take the bins out');
  const sent = store.calls.find(([c]) => c === 'todo_save_reminder')[1];
  expect(sent).toEqual({ userId: 'u', memoryId: null, form: { name: 'Take the bins out', at: Math.floor(new Date('2031-03-05T18:30').getTime() / 1000), repeat: 'wed+sun@18:30', note: 'Green bin this week', say: 'Bins, before the truck comes' } });
  // The form is closed, and the notes show under the task.
  expect(screen.queryByLabelText('What to be reminded of')).toBeNull();
  expect(screen.getByText('Green bin this week')).toBeInTheDocument();
});

test('the pencil opens the form on a task with what it holds, and a repeat can be set again after it was stopped', async () => {
  const at = Math.floor(new Date('2031-03-07T09:00').getTime() / 1000);
  store.items = [task({ id: 4, name: 'Write the blog post', due: at, note: 'Draft is in the folder' })];
  render(<TodoModal kit={kit} userId="u" onClose={() => {}} />);
  fireEvent.click(await screen.findByRole('button', { name: 'Change "Write the blog post"' }));
  expect(screen.getByLabelText('What to be reminded of')).toHaveValue('Write the blog post');
  expect(screen.getByLabelText('Day')).toHaveValue('2031-03-07');
  expect(screen.getByLabelText('Time')).toHaveValue('09:00');
  expect(screen.getByLabelText('Notes')).toHaveValue('Draft is in the folder');
  fireEvent.change(screen.getByLabelText('Repeat'), { target: { value: 'monthly' } });
  expect(screen.getByText('On day 7 of every month.')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(store.calls.some(([c]) => c === 'todo_save_reminder')).toBe(true));
  expect(store.calls.find(([c]) => c === 'todo_save_reminder')[1]).toEqual({ userId: 'u', memoryId: 4, form: { name: 'Write the blog post', at, repeat: 'monthly-7@09:00', note: 'Draft is in the folder', say: null } });
  // Cancel sends nothing.
  fireEvent.click(await screen.findByRole('button', { name: 'Change "Write the blog post"' }));
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(store.calls.filter(([c]) => c === 'todo_save_reminder')).toHaveLength(1);
});
