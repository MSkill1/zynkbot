import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitsPanel from './KitsPanel';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('./ControlsPage', () => ({ children, title, subtitle, onClose, closeLabel }) => {
  const R = require('react');
  return R.createElement('div', { role: 'dialog', 'aria-label': title }, R.createElement('h1', null, title), R.createElement('div', null, subtitle),
    R.createElement('button', { onClick: onClose }, closeLabel), children);
});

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
  // Over: the card opens its page, which has where to buy it and the code box, and no way to switch it on.
  fireEvent.click(screen.getByLabelText('Pantry: what it does and what it costs'));
  expect(await screen.findByPlaceholderText('PANTRY-XXXX-XXXX-XXXX')).toBeInTheDocument();
  expect(screen.queryByText(/Try it free|Turn it on/)).not.toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('set_kit_enabled', expect.anything());
});

test('until it is bought, a paid kit that is off shows its description, price and bonus, and is switched on from there', async () => {
  kits = [
    kit({ id: 'grocery', name: 'Grocery' }),
    kit({ id: 'scanner', name: 'Scanner', paid: true, access: 'trial', trial_days_left: 7, price: '$4.99, one time', tagline: 'Point the phone at a barcode.', how: ['The scanner is part of Zynkbot.'], intro: ['Tap Scan above the message box.'] }),
    kit({ id: 'diet', name: 'Diet', paid: true, kind: 'snapin', access: 'trial', trial_days_left: 7, price: '$4.99 a month, or $39 a year', includes: ['scanner'], bonus: 'The Scanner kit comes with it, as a thank you.', how: ['A food log.'] }),
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'owned', price: '$9.99, one time' }),
  ];
  const { unmount } = render(<KitsPanel userId="u" />);
  await screen.findByText(/Grocery/);
  // Grocery (free) and Kitchen (bought) are the kits themselves, with their switches; Scanner has none yet.
  expect(screen.getAllByRole('checkbox')).toHaveLength(2);
  fireEvent.click(screen.getByLabelText('Scanner: what it does and what it costs'));
  const page = await screen.findByRole('dialog', { name: 'Scanner' });
  expect(page).toHaveTextContent('The scanner is part of Zynkbot.');
  expect(page).toHaveTextContent('Tap Scan above the message box.');
  expect(page).toHaveTextContent('$4.99, one time');
  // A paid kit says why it is paid, and that nothing needed is among the paid ones.
  expect(page).toHaveTextContent('Why it is paid');
  expect(page).toHaveTextContent('Zynkbot is free, and one person builds it.');
  expect(page).toHaveTextContent('everything else in Zynkbot stay free');
  expect(page).toHaveTextContent('This kit comes free with the Diet snap-in: buy Diet and it is yours for good.');
  expect(page).toHaveTextContent('containai.ai/zynkbot/kits');
  expect(screen.getByLabelText('Purchase code')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Try it free for 7 days'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('set_kit_enabled', { kitId: 'scanner', enabled: true, answers: {} }));
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  unmount();

  // Diet's page carries the bonus and its own price.
  render(<KitsPanel userId="u" kind="snapin" />);
  fireEvent.click(await screen.findByLabelText('Diet: what it does and what it costs'));
  const diet = await screen.findByRole('dialog', { name: 'Diet' });
  expect(diet).toHaveTextContent('Bonus');
  expect(diet).toHaveTextContent('The Scanner kit comes with it, as a thank you.');
  expect(diet).toHaveTextContent('$4.99 a month, or $39 a year');
  fireEvent.click(screen.getByText('Back to the snap-ins'));
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
});

test('in the beta the page says there is nothing to buy, and a kit that is on keeps a way to its price', async () => {
  kits = [
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', price: '$9.99, one time', how: ['Cooks from what you have.'] }),
    kit({ id: 'scanner', name: 'Scanner', paid: true, access: 'beta', enabled: true, price: '$4.99, one time' }),
  ];
  render(<KitsPanel userId="u" />);
  fireEvent.click(await screen.findByLabelText('Kitchen: what it does and what it costs'));
  const page = await screen.findByRole('dialog', { name: 'Kitchen' });
  expect(page).toHaveTextContent('Free while Zynkbot is in beta, and there is nothing to buy yet.');
  expect(screen.queryByLabelText('Purchase code')).not.toBeInTheDocument();
  expect(screen.getByText('Turn it on')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Back to the kits'));
  // Scanner is on: it is the kit itself, with its switch, and a link to the same page.
  expect(screen.getAllByRole('checkbox')).toHaveLength(1);
  fireEvent.click(screen.getByText('About and price'));
  expect(await screen.findByRole('dialog', { name: 'Scanner' })).toHaveTextContent('$4.99, one time');
  expect(screen.queryByText('Turn it on')).not.toBeInTheDocument();
});
