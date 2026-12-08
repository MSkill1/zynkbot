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
  if (cmd === 'todo_clear_time') { store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, due: null } : i)); return null; }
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
