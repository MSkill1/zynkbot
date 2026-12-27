import React from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import GroceryListModal, { localDay, localDayOf } from './GroceryListModal';

// The Tauri bridge as the list window sees it.
const now = new Date().toISOString().slice(0, 19).replace('T', ' ');
const store = { items: [] };
// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  if (cmd === 'kit_items') return store.items;
  if (cmd === 'kit_set_item_state') {
    // As kits.rs: "cart" is a needed item carrying the day it was ticked.
    store.items = store.items.map((i) => (i.id !== args.memoryId ? i : args.state === 'cart'
      ? { ...i, state: 'needed', cart_since: localDay() }
      : { ...i, state: args.state, cart_since: null }));
    return null;
  }
  if (cmd === 'kit_finish_shopping') {
    const n = store.items.filter((i) => i.cart_since).length;
    store.items = store.items.map((i) => (i.cart_since ? { ...i, state: 'bought', cart_since: null, last_bought: localDay(), bought_count: (i.bought_count || 0) + 1 } : i));
    return n;
  }
  if (cmd === 'kit_set_quantity') { store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, quantity: args.quantity } : i)); return null; }
  if (cmd === 'kit_forget_item') { store.items = store.items.filter((i) => i.id !== args.memoryId); return null; }
  throw new Error('unexpected ' + cmd);
};
beforeEach(() => {
  mockInvoke.mockImplementation(bridge);
  store.items = [
    { id: 1, name: 'Milk', state: 'needed', section: 'dairy', bought_count: 0 },
    { id: 2, name: 'Coffee', state: 'removed', section: 'other', bought_count: 0, updated_at: now },
  ];
});
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('./ControlsPage', () => ({ children, title, intro }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), R.createElement('div', { 'data-testid': 'intro' }, intro), children);
});

const kit = { id: 'grocery', name: 'Grocery', icon: '🛒', sections: ['dairy', 'other'] };

// A row that came from another device carries its date as "2026-12-05T10:00:00+00:00", not
// as SQLite writes it. Until 2026-12-17 the window could not read that, so on a second
// device nothing was ever offered to put back (tester Mike, beta 2).
const fromAnotherDevice = (ms) => new Date(ms).toISOString().slice(0, 19) + '+00:00';
test('an item taken off on another device is offered to put back as well, for a week', async () => {
  store.items = [
    { id: 2, name: 'Coffee', state: 'removed', section: 'other', bought_count: 0, updated_at: fromAnotherDevice(Date.now() - 3600000) },
    { id: 3, name: 'Tea', state: 'removed', section: 'other', bought_count: 0, updated_at: fromAnotherDevice(Date.now() - 8 * 86400000) },
  ];
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  expect(await screen.findByText('Taken off the list')).toBeInTheDocument();
  expect(screen.getByLabelText('Forget Coffee')).toBeInTheDocument();
  expect(screen.queryByLabelText('Forget Tea')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('Put back'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_set_item_state', { memoryId: 2, state: 'needed' }));
  await waitFor(() => expect(screen.queryByText('Taken off the list')).not.toBeInTheDocument());
});

// "removed today" is said against the day on this device's clock (2026-12-23). A row's time
// is world time: cut at its tenth character, an item taken off at 8:30 in the evening in
// New York carried the next day's date, and still read "removed today" the day after.
const asSqliteWrites = (date) => date.toISOString().slice(0, 19).replace('T', ' ');
test('the day an item was taken off is the day on this clock', () => {
  const evening = new Date(2026, 11, 22, 20, 30); // 8:30 PM on the clock of the machine that runs the test
  expect(localDayOf(asSqliteWrites(evening))).toBe('2026-12-22');
  expect(localDayOf(fromAnotherDevice(evening.getTime()))).toBe('2026-12-22');
  expect(localDayOf('')).toBe('');
});
test('an item taken off yesterday evening says yesterday', async () => {
  const then = new Date();
  then.setDate(then.getDate() - 1);
  then.setHours(20, 30, 0, 0);
  store.items = [{ id: 2, name: 'Coffee', state: 'removed', section: 'other', bought_count: 0, updated_at: asSqliteWrites(then) }];
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  expect(await screen.findByText(/removed yesterday/)).toBeInTheDocument();
});

test('an item under Taken off the list can be put back or forgotten', async () => {
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  expect(await screen.findByText('Taken off the list')).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Forget Coffee'));
  await waitFor(() => expect(screen.queryByText('Taken off the list')).not.toBeInTheDocument());
  expect(mockInvoke).toHaveBeenCalledWith('kit_forget_item', { memoryId: 2 });
  expect(screen.getByText('Milk')).toBeInTheDocument();
});

// KI-165 (Matt, 2026-12-09: "I have peanut butter, but add it to the grocery list anyway
// because I'm running low"): the list says which things there is still some of at home.
test('a thing that is running low says so on the list, and a thing that is out does not', async () => {
  store.items = [
    { id: 1, name: 'Milk', state: 'needed', section: 'dairy', bought_count: 0 },
    { id: 3, name: 'Peanut butter', state: 'needed', section: 'other', bought_count: 0, low: true },
  ];
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Peanut butter');
  // Said once, on the row of the thing it is about.
  expect(screen.getAllByText(/running low/)).toHaveLength(1);
  expect(screen.getByRole('checkbox', { name: /Peanut butter.*running low/ })).toBeInTheDocument();
  expect(screen.queryByRole('checkbox', { name: /Milk.*running low/ })).not.toBeInTheDocument();
});

test('the explanation says the Kitchen kit reads this list', async () => {
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Milk');
  expect(screen.getByTestId('intro')).toHaveTextContent('The Kitchen kit shares this list.');
});

test('a tick moves an item to the cart, an untick moves it back, and Done shopping marks it bought', async () => {
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  const box = () => within(screen.getByText('Milk').closest('label')).getByRole('checkbox');   // eslint-disable-line testing-library/no-node-access
  await screen.findByText('Milk');
  expect(screen.queryByText('In the cart')).not.toBeInTheDocument();

  fireEvent.click(box());
  expect(await screen.findByText('In the cart')).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith('kit_set_item_state', { memoryId: 1, state: 'cart' });
  expect(box()).toBeChecked();
  expect(screen.queryByText('Bought before')).not.toBeInTheDocument();   // not bought yet

  fireEvent.click(box());                                                 // put back
  await waitFor(() => expect(screen.queryByText('In the cart')).not.toBeInTheDocument());
  expect(box()).not.toBeChecked();

  fireEvent.click(box());
  fireEvent.click(await screen.findByRole('button', { name: 'Done shopping' }));
  expect(await screen.findByText('Bought before')).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith('kit_finish_shopping', { kitId: 'grocery', userId: 'u' });
  expect(screen.queryByText('In the cart')).not.toBeInTheDocument();
  expect(screen.getByText(/bought today/)).toBeInTheDocument();
});

test('plus and minus set how many of an item to get', async () => {
  store.items = [
    { id: 1, name: 'Powerade zero', state: 'needed', section: 'drinks', bought_count: 0 },
    { id: 2, name: 'Chicken', state: 'needed', section: 'meat and fish', quantity: 'two pounds', bought_count: 0 },
  ];
  render(<GroceryListModal kit={{ id: 'grocery', name: 'Grocery', sections: ['drinks', 'meat and fish', 'other'] }} userId="u" onClose={() => {}} />);
  await screen.findByText('Powerade zero');
  // One of a thing shows no number and no minus.
  expect(screen.queryByLabelText('One fewer Powerade zero')).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('One more Powerade zero'));
  await screen.findByText('×2');
  expect(mockInvoke).toHaveBeenCalledWith('kit_set_quantity', { memoryId: 1, quantity: '2' });
  fireEvent.click(screen.getByLabelText('One more Powerade zero'));
  await screen.findByText('×3');
  fireEvent.click(screen.getByLabelText('One fewer Powerade zero'));
  await screen.findByText('×2');
  // Back to one clears the amount.
  fireEvent.click(screen.getByLabelText('One fewer Powerade zero'));
  await waitFor(() => expect(screen.queryByText(/×/)).not.toBeInTheDocument());
  expect(mockInvoke).toHaveBeenLastCalledWith('kit_items', expect.anything());
  expect(mockInvoke).toHaveBeenCalledWith('kit_set_quantity', { memoryId: 1, quantity: null });
  // An amount in words is shown as said and has no plus or minus; a tap on plus never ticks the item.
  expect(screen.getByText(/two pounds/)).toBeInTheDocument();
  expect(screen.queryByLabelText('One more Chicken')).not.toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('kit_set_item_state', expect.anything());
});
