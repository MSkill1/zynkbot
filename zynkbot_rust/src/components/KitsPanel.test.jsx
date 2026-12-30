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
  // The button stands at the top, with the reading under it (Matt, 2026-12-24).
  const turnOn = screen.getByText('Turn it on');
  expect(turnOn.compareDocumentPosition(screen.getByText('What it costs')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(turnOn.compareDocumentPosition(screen.getByText('How it works, and where your data is')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  fireEvent.click(screen.getByText('Back to the kits'));
  // Scanner is on: it is the kit itself, with its switch, and a link to the same page.
  expect(screen.getAllByRole('checkbox')).toHaveLength(1);
  fireEvent.click(screen.getByText('About and price'));
  expect(await screen.findByRole('dialog', { name: 'Scanner' })).toHaveTextContent('$5, one time');
  expect(screen.queryByText('Turn it on')).not.toBeInTheDocument();
});

// A copy built for the Play Store (the list says pay_here false) shows no price and no place
// to buy (Matt, 2026-12-09: a Play copy shows no price and sells nothing). The box for a
// code someone already has stays.
test('a Play Store copy shows no price and no place to buy, and keeps the box for a code', async () => {
  kits = [
    kit({ id: 'scanner', name: 'Scanner', paid: true, access: 'trial', trial_days_left: 7, price: '$5, one time', how: ['The scanner is part of Zynkbot.'] }),
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', enabled: true, price: '$10, one time' }),
    kit({ id: 'todo', name: 'To-do', paid: true, access: 'trial', trial_days_left: 3, enabled: true, price: '$4, one time' }),
  ];
  mockInvoke.mockImplementation(async (cmd) => (cmd === 'list_kits' ? { kits, future: [], pay_here: false } : null));
  render(<KitsPanel userId="u" />);
  fireEvent.click(await screen.findByLabelText('Scanner: what it does and what it costs'));
  const page = await screen.findByRole('dialog', { name: 'Scanner' });
  expect(page).toHaveTextContent('The scanner is part of Zynkbot.');
  expect(page).not.toHaveTextContent('$5');
  expect(page).not.toHaveTextContent('containai.ai/zynkbot/kits');
  expect(page).not.toHaveTextContent('Buy it at');
  expect(page).toHaveTextContent('Enter a purchase code');
  expect(screen.getByLabelText('Purchase code')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Back to the kits'));
  // A kit that is on: its link says "About", and its page has no price either.
  expect(screen.queryByText('About and price')).not.toBeInTheDocument();
  fireEvent.click(screen.getAllByText('About')[0]);
  expect(await screen.findByRole('dialog', { name: 'Kitchen' })).not.toHaveTextContent('$10');
  fireEvent.click(screen.getByText('Back to the kits'));
  // In its free days, the box for a code opens without the sentence that says where to buy.
  fireEvent.click(screen.getByText('Enter a purchase code'));
  expect(screen.getByPlaceholderText('TODO-XXXX-XXXX-XXXX')).toBeInTheDocument();
  expect(document.body).not.toHaveTextContent('containai.ai/zynkbot/kits');
  expect(document.body).not.toHaveTextContent('$');
});

// "Your answers" on a kit's card: its questions open with what was answered, and an emptied
// answer is saved empty. (Until 2026-12-21 a button in the Kits & snap-ins list led here too.)
test('Your answers on a kit\'s card opens its questions with what was told', async () => {
  const q = [{ id: 'diet', text: 'Are you following a way of eating right now?' }, { id: 'household', text: 'How many people do you usually cook for?' }];
  kits = [
    kit({ id: 'grocery', name: 'Grocery', enabled: true, questions: [{ id: 'store', text: 'Which store do you usually shop at?' }], answers: { store: 'the corner shop' } }),
    kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', enabled: true, questions: q, answers: { diet: 'keto', household: '2' } }),
  ];
  const notify = jest.fn();
  // The kit has a card that says what you can say; it is for the first switch-on only.
  kits[1].intro = ['Ask what you can make tonight.'];
  render(<KitsPanel userId="u" notify={notify} />);
  await screen.findByText(/Kitchen/);
  // Two kits asked something, so there are two links; the Kitchen's is the second.
  fireEvent.click(screen.getAllByText('Your answers')[1]);
  const box = await screen.findByDisplayValue('keto');
  // The line over the questions says what they are, for a kit that is already on.
  expect(screen.getByText(/What you told this kit\. Zynkbot keeps the answers in mind while it is on/)).toBeInTheDocument();
  expect(screen.getByText('Are you following a way of eating right now?')).toBeInTheDocument();
  // Only the kit asked for: Grocery's question is not open.
  expect(screen.queryByText('Which store do you usually shop at?')).not.toBeInTheDocument();
  fireEvent.change(box, { target: { value: '' } });
  fireEvent.click(screen.getByText('Save'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('set_kit_enabled', { kitId: 'kitchen', enabled: true, answers: { diet: '', household: '2' } }));
  // Saved, the questions close and do not open again by themselves.
  await waitFor(() => expect(screen.queryByText('Are you following a way of eating right now?')).not.toBeInTheDocument());
  // The person is told it was kept, and the card for a kit just switched on stays shut.
  await waitFor(() => expect(notify).toHaveBeenCalledWith('Saved your answers for the Kitchen kit.'));
  expect(screen.queryByText('Ask what you can make tonight.')).not.toBeInTheDocument();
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
