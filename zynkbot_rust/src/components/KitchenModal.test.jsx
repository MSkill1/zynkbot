/* eslint-disable testing-library/no-node-access, testing-library/prefer-find-by */
import React, { useState } from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitchenModal from './KitchenModal';
import { localDay } from './GroceryListModal';

// The Tauri bridge, as the app sees it: set_kit_enabled stores the answers, list_kits reads them back.
const store = { answers: {}, grocery: [] };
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
  if (cmd === 'list_kits') return { kits: [{ ...baseKit, answers: store.answers }], future: [] };
  throw new Error('unexpected ' + cmd);
};
beforeEach(() => { mockInvoke.mockImplementation(bridge); store.answers = {}; store.grocery = []; });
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
  ],
  prompts: [{ label: 'My kitchen', action: 'open_kitchen', text: 'What can I make tonight from what I have?' }],
};

// What App.jsx does: kitsOn is reloaded after a change, and the window gets the fresh kit.
function Host() {
  const [kitsOn, setKitsOn] = useState([{ ...baseKit, answers: store.answers }]);
  const loadKits = async () => { const v = await mockInvoke('list_kits'); setKitsOn(v.kits.filter((k) => k.enabled)); };
  return <KitchenModal kit={kitsOn.find((k) => k.id === 'kitchen')} userId="u" onClose={() => {}} onChanged={loadKits} onAsk={() => {}} />;
}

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
  fireEvent.click(screen.getByText(/Usual items/));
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
