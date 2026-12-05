/* eslint-disable testing-library/no-node-access, testing-library/prefer-find-by */
import React, { useState } from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitchenModal from './KitchenModal';

// The Tauri bridge, as the app sees it: set_kit_enabled stores the answers, list_kits reads them back.
const store = { answers: {}, grocery: [] };
// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  if (cmd === 'set_kit_enabled') { store.answers = args.answers; return null; }
  if (cmd === 'kit_items') return store.grocery;
  if (cmd === 'kit_set_item_state') { store.grocery = store.grocery.map((i) => (i.id === args.memoryId ? { ...i, state: args.state, last_bought: new Date().toISOString().slice(0, 10) } : i)); return null; }
  if (cmd === 'list_kits') return { kits: [{ ...baseKit, answers: store.answers }], future: [] };
  throw new Error('unexpected ' + cmd);
};
beforeEach(() => { mockInvoke.mockImplementation(bridge); });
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

test('unticking a usual item moves it to Usual items and saves without it', async () => {
  store.answers = { diet: 'keto', cupboard: 'rice, flour, chocolate' };
  render(<Host />);
  expect(screen.getByText('chocolate')).toBeInTheDocument();
  expect(screen.getByText('Usual items (1 more)')).toBeInTheDocument();      // sugar

  const row = screen.getByText('chocolate').closest('label');
  fireEvent.click(within(row).getByRole('checkbox'));

  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('set_kit_enabled', expect.anything()));
  const saved = mockInvoke.mock.calls.filter((c) => c[0] === 'set_kit_enabled').pop()[1].answers;
  expect(saved.cupboard).toBe('rice, flour');
  expect(saved.diet).toBe('keto');

  // After the parent reloads the kits, chocolate is still unticked and sits under Usual items.
  await waitFor(() => expect(screen.getByText('Usual items (2 more)')).toBeInTheDocument());
  fireEvent.click(screen.getByText('Usual items (2 more)'));
  // The usual grid holds every usual item in its fixed order; chocolate is unticked there, rice ticked.
  const usual = screen.getAllByText('chocolate');
  expect(usual).toHaveLength(1);
  expect(within(usual[0].closest('label')).getByRole('checkbox')).not.toBeChecked();
  expect(screen.getByText('sugar')).toBeInTheDocument();
  const rice = screen.getAllByText('rice');
  expect(rice).toHaveLength(2);
  expect(within(rice[1].closest('label')).getByRole('checkbox')).toBeChecked();
});

test('an own item is added after the usual ones and survives ticking a usual one', async () => {
  store.answers = { cupboard: 'rice' };
  render(<Host />);
  const inputs = screen.getAllByPlaceholderText('Add something…');
  fireEvent.change(inputs[0], { target: { value: 'plantain flour' } });
  fireEvent.keyDown(inputs[0], { key: 'Enter' });
  await waitFor(() => expect(store.answers.cupboard).toBe('rice, plantain flour'));
  fireEvent.click(screen.getByText(/Usual items/));
  fireEvent.click(within(screen.getByText('sugar').closest('label')).getByRole('checkbox'));
  await waitFor(() => expect(store.answers.cupboard).toBe('rice, sugar, plantain flour'));
});

test('ticking an item under Out moves it to Got lately', async () => {
  store.answers = {};
  store.grocery = [{ id: 7, name: 'chicken', state: 'needed', last_bought: null, bought_count: 0 }];
  render(<Host />);
  const row = (await screen.findByText('chicken')).closest('label');
  expect(screen.getByText('Out, on the Grocery list')).toBeInTheDocument();
  fireEvent.click(within(row).getByRole('checkbox'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_set_item_state', { memoryId: 7, state: 'bought' }));
  await waitFor(() => expect(screen.queryByText('Out, on the Grocery list')).not.toBeInTheDocument());
  expect(screen.getByText('chicken').closest('label')).toBeNull();   // now a plain line under Got lately
  store.grocery = [];
});
