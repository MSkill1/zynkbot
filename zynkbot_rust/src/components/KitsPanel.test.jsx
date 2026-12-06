import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitsPanel from './KitsPanel';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));

const kit = (o) => ({ icon: '', tagline: '', questions: [], intro: [], how: [], enabled: false, unlocked: true, paid: false, kind: '', access: 'free', trial_days_left: 0, ...o });
let kits;
beforeEach(() => {
  kits = [
    kit({ id: 'grocery', name: 'Grocery' }),
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta' }),
    kit({ id: 'diet', name: 'Diet', paid: true, kind: 'snapin', access: 'beta' }),
  ];
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'list_kits') return { kits, future: [['Garden', '🌱']] };
    return null;
  });
});

test('the Kits page lists the kits and the Snap-ins page lists Diet', async () => {
  const { unmount } = render(<KitsPanel userId="u" />);
  await screen.findByText(/Grocery/);
  expect(screen.getByText(/Kitchen/)).toBeInTheDocument();
  expect(screen.queryByText(/Diet/)).not.toBeInTheDocument();
  expect(screen.getByText('Later')).toBeInTheDocument();
  expect(screen.getByText(/A paid kit, free while Zynkbot is in beta/)).toBeInTheDocument();
  unmount();

  render(<KitsPanel userId="u" kind="snapin" />);
  await screen.findByText(/Diet/);
  expect(screen.queryByText(/Grocery/)).not.toBeInTheDocument();
  expect(screen.queryByText('Later')).not.toBeInTheDocument();
  expect(screen.getByText(/A paid snap-in, free while Zynkbot is in beta. After the beta it is free for the first 7 days/)).toBeInTheDocument();
  expect(screen.getByText('Forget everything from this snap-in')).toBeInTheDocument();
});

test('the free days are said before, during and after', async () => {
  kits = [
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'trial', trial_days_left: 7 }),
    kit({ id: 'meals', name: 'Meals', paid: true, access: 'trial', trial_days_left: 1, enabled: true }),
    kit({ id: 'pantry', name: 'Pantry', paid: true, access: 'ended', unlocked: false }),
  ];
  render(<KitsPanel userId="u" />);
  await screen.findByText(/Free for 7 days from when you switch it on: no card, no account/);
  expect(screen.getByText(/Free trial: 1 day left/)).toBeInTheDocument();
  expect(screen.getByText(/Your 7 free days are over. What it kept is still here/)).toBeInTheDocument();
  // Over: the tick opens the code box and switches nothing on.
  fireEvent.click(screen.getAllByRole('checkbox')[2]);
  await waitFor(() => expect(screen.getByPlaceholderText('PANTRY-XXXX-XXXX-XXXX')).toBeInTheDocument());
  expect(mockInvoke).not.toHaveBeenCalledWith('set_kit_enabled', expect.anything());
});
