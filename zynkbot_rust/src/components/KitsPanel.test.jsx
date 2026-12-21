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
    kit({ id: 'scanner', name: 'Scanner', paid: true, access: 'trial', trial_days_left: 7, price: '$5, one time', tagline: 'Point the phone at a barcode.', how: ['The scanner is part of Zynkbot.'], intro: ['Tap Scan above the message box.'] }),
    kit({ id: 'diet', name: 'Diet', paid: true, kind: 'snapin', access: 'trial', trial_days_left: 7, price: '$5 a month, or $40 a year', includes: ['scanner'], bonus: 'The Scanner kit comes with it, as a thank you.', how: ['A food log.'] }),
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'owned', price: '$10, one time' }),
  ];
  const { unmount } = render(<KitsPanel userId="u" />);
  await screen.findByText(/Grocery/);
  // Grocery (free) and Kitchen (bought) are the kits themselves, with their switches; Scanner has none yet.
  expect(screen.getAllByRole('checkbox')).toHaveLength(2);
  fireEvent.click(screen.getByLabelText('Scanner: what it does and what it costs'));
  const page = await screen.findByRole('dialog', { name: 'Scanner' });
  expect(page).toHaveTextContent('The scanner is part of Zynkbot.');
  expect(page).toHaveTextContent('Tap Scan above the message box.');
  expect(page).toHaveTextContent('$5, one time');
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
  expect(diet).toHaveTextContent('$5 a month, or $40 a year');
  fireEvent.click(screen.getByText('Back to the snap-ins'));
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
});

test('in the beta the page says there is nothing to buy, and a kit that is on keeps a way to its price', async () => {
  kits = [
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', price: '$10, one time', how: ['Cooks from what you have.'] }),
    kit({ id: 'scanner', name: 'Scanner', paid: true, access: 'beta', enabled: true, price: '$5, one time' }),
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
  expect(await screen.findByRole('dialog', { name: 'Scanner' })).toHaveTextContent('$5, one time');
  expect(screen.queryByText('Turn it on')).not.toBeInTheDocument();
});

// Sent here from "Change your answers" in the Kits & snap-ins list (2026-12-19): the kit's
// questions are open on arrival, with what was answered, and an emptied answer is saved empty.
test('sent to change a kit\'s answers, the page opens its questions with what was told', async () => {
  const q = [{ id: 'diet', text: 'Are you following a way of eating right now?' }, { id: 'household', text: 'How many people do you usually cook for?' }];
  kits = [
    kit({ id: 'grocery', name: 'Grocery', enabled: true, questions: [{ id: 'store', text: 'Which store do you usually shop at?' }], answers: { store: 'the corner shop' } }),
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', enabled: true, questions: q, answers: { diet: 'keto', household: '2' } }),
  ];
  const seen = [];
  Element.prototype.scrollIntoView = function () { seen.push(this.getAttribute('data-kit')); };
  const notify = jest.fn();
  // The kit has a card that says what you can say; it is for the first switch-on only.
  kits[1].intro = ['Ask what you can make tonight.'];
  render(<KitsPanel userId="u" openAnswers="kitchen" notify={notify} />);
  const box = await screen.findByDisplayValue('keto');
  // The line over the questions says what they are, for a kit that is already on.
  expect(screen.getByText(/What you told this kit\. Zynkbot keeps the answers in mind while it is on/)).toBeInTheDocument();
  expect(screen.getByText('Are you following a way of eating right now?')).toBeInTheDocument();
  // Only the kit asked for: Grocery's question is not open.
  expect(screen.queryByText('Which store do you usually shop at?')).not.toBeInTheDocument();
  // Its card was brought into view, once: typing does not move the page again.
  expect(seen).toEqual(['kitchen']);
  fireEvent.change(box, { target: { value: '' } });
  expect(seen).toEqual(['kitchen']);
  fireEvent.click(screen.getByText('Save'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('set_kit_enabled', { kitId: 'kitchen', enabled: true, answers: { diet: '', household: '2' } }));
  // Saved, the questions close and do not open again by themselves.
  await waitFor(() => expect(screen.queryByText('Are you following a way of eating right now?')).not.toBeInTheDocument());
  // The person is told it was kept, and the card for a kit just switched on stays shut.
  await waitFor(() => expect(notify).toHaveBeenCalledWith('Saved your answers for the Kitchen kit.'));
  expect(screen.queryByText('Ask what you can make tonight.')).not.toBeInTheDocument();
  delete Element.prototype.scrollIntoView;
});

test('a kit that is off, or one this page does not list, opens nothing', async () => {
  kits = [
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', enabled: false, questions: [{ id: 'diet', text: 'Are you following a way of eating right now?' }] }),
    kit({ id: 'diet', name: 'Diet', paid: true, kind: 'snapin', access: 'beta', enabled: true, questions: [{ id: 'kcal', text: 'Calories a day?' }] }),
  ];
  const { unmount } = render(<KitsPanel userId="u" openAnswers="kitchen" />);
  await screen.findByText(/Kitchen/);
  expect(screen.queryByText('Are you following a way of eating right now?')).not.toBeInTheDocument();
  unmount();
  // Diet is listed on the Snap-ins page, so the Kits page opens nothing for it; the Snap-ins page does.
  const view = render(<KitsPanel userId="u" openAnswers="diet" />);
  await screen.findByText(/Kitchen/);
  expect(screen.queryByText('Calories a day?')).not.toBeInTheDocument();
  view.unmount();
  render(<KitsPanel userId="u" kind="snapin" openAnswers="diet" />);
  expect(await screen.findByText('Calories a day?')).toBeInTheDocument();
});

test('a kit switched on for the first time still gets its questions as questions and its card of what you can say', async () => {
  kits = [kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'owned', enabled: false, intro: ['Ask what you can make tonight.'],
    questions: [{ id: 'diet', text: 'Are you following a way of eating right now?' }] })];
  const notify = jest.fn();
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'set_kit_enabled') { kits = [{ ...kits[0], enabled: args.enabled, answers: args.answers || {} }]; return null; }
    if (cmd === 'list_kits') return { kits, future: [] };
    return null;
  });
  render(<KitsPanel userId="u" notify={notify} />);
  fireEvent.click(await screen.findByRole('checkbox'));
  expect(screen.getByText(/A couple of questions first\. Zynkbot keeps the answers in mind while the kit is on/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Turn on'));
  expect(await screen.findByText('Ask what you can make tonight.')).toBeInTheDocument();
  expect(notify).not.toHaveBeenCalled();
});
