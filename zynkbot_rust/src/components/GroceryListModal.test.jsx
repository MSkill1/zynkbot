import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import GroceryListModal from './GroceryListModal';

// The Tauri bridge as the list window sees it.
const now = new Date().toISOString().slice(0, 19).replace('T', ' ');
const store = { items: [] };
// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  if (cmd === 'kit_items') return store.items;
  if (cmd === 'kit_set_item_state') { store.items = store.items.map((i) => (i.id === args.memoryId ? { ...i, state: args.state } : i)); return null; }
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

test('an item under Taken off the list can be put back or forgotten', async () => {
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  expect(await screen.findByText('Taken off the list')).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Forget Coffee'));
  await waitFor(() => expect(screen.queryByText('Taken off the list')).not.toBeInTheDocument());
  expect(mockInvoke).toHaveBeenCalledWith('kit_forget_item', { memoryId: 2 });
  expect(screen.getByText('Milk')).toBeInTheDocument();
});

test('the explanation says the Kitchen kit reads this list', async () => {
  render(<GroceryListModal kit={kit} userId="u" onClose={() => {}} />);
  await screen.findByText('Milk');
  expect(screen.getByTestId('intro')).toHaveTextContent('The Kitchen kit reads this list.');
});
