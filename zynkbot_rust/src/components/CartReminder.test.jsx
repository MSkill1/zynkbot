import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import CartReminder from './CartReminder';
import { localDay } from './GroceryListModal';

const store = { items: [] };
// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
beforeEach(() => {
  localStorage.clear();
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'kit_items') return store.items;
    if (cmd === 'kit_finish_shopping') { const n = store.items.length; store.items = []; return n; }
    throw new Error('unexpected ' + cmd);
  });
});
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));

const yesterday = localDay(new Date(Date.now() - 86400000));

test('a cart left from yesterday is asked about, and Yes marks it bought', async () => {
  store.items = [{ id: 1, name: 'Milk', state: 'needed', cart_since: yesterday }, { id: 2, name: 'Eggs', state: 'needed', cart_since: null }];
  render(<CartReminder on userId="u" />);
  expect(await screen.findByText('Did you finish shopping?')).toBeInTheDocument();
  expect(screen.getByText(/One thing is still in your cart on the Grocery list: Milk\./)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Yes, I bought it'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_finish_shopping', { kitId: 'grocery', userId: 'u' }));
  await waitFor(() => expect(screen.queryByText('Did you finish shopping?')).not.toBeInTheDocument());
});

test('Not yet changes nothing and the question waits until tomorrow', async () => {
  store.items = [{ id: 1, name: 'Milk', state: 'needed', cart_since: yesterday }];
  const { unmount } = render(<CartReminder on userId="u" />);
  fireEvent.click(await screen.findByText('Not yet'));
  await waitFor(() => expect(screen.queryByText('Did you finish shopping?')).not.toBeInTheDocument());
  expect(mockInvoke).not.toHaveBeenCalledWith('kit_finish_shopping', expect.anything());
  unmount();
  render(<CartReminder on userId="u" />);
  await new Promise((r) => setTimeout(r, 50));
  expect(screen.queryByText('Did you finish shopping?')).not.toBeInTheDocument();
});

test("today's cart is not asked about, and nothing is asked with the kit off", async () => {
  store.items = [{ id: 1, name: 'Milk', state: 'needed', cart_since: localDay() }];
  const { unmount } = render(<CartReminder on userId="u" />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kit_items', expect.anything()));
  expect(screen.queryByText('Did you finish shopping?')).not.toBeInTheDocument();
  unmount();
  mockInvoke.mockClear();
  store.items = [{ id: 1, name: 'Milk', state: 'needed', cart_since: yesterday }];
  render(<CartReminder on={false} userId="u" />);
  await new Promise((r) => setTimeout(r, 50));
  expect(mockInvoke).not.toHaveBeenCalled();
});
