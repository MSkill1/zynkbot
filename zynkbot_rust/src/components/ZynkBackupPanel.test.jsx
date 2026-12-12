import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import ZynkBackupPanel from './ZynkBackupPanel';
import CloudBackupSettings from './CloudBackupSettings';

const mockInvoke = jest.fn();
const mockOpen = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: (...a) => mockOpen(...a) }));
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: async () => false }));

// What the app answers, by command. A function is called with the arguments.
let app;
beforeEach(() => {
  localStorage.clear();
  mockInvoke.mockReset(); mockOpen.mockReset();
  app = { zynk_backup_state: { available: false } };
  mockInvoke.mockImplementation(async (cmd, args) => {
    const answer = app[cmd];
    if (answer instanceof Error) throw answer.message;
    return typeof answer === 'function' ? answer(args) : (answer ?? {});
  });
});
const called = (cmd) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const jan9 = Math.floor(new Date(2027, 0, 9, 12).getTime() / 1000);
const active = { status: 'active', can_upload: true, can_download: true, paid_until: jan9, ends_at_period_end: false, restore_until: null, latest: null };

test('until the service exists the panel draws nothing, and the Storage panel is as it was', async () => {
  const view = render(<ZynkBackupPanel />);
  await waitFor(() => expect(called('zynk_backup_state').length).toBe(1));
  expect(view.container).toBeEmptyDOMElement();
  view.unmount();
  render(<CloudBackupSettings />);
  await screen.findByText(/Backup storage/);
  expect(screen.queryByText(/Zynk Backup/)).not.toBeInTheDocument();
  expect(screen.getByText('Not set up')).toBeInTheDocument();
});

test('a person signs in with the code from the email, and is then offered the two plans', async () => {
  app.zynk_backup_state = { available: true, signed_in: false, email: null, pay_here: true };
  const onChange = jest.fn();
  render(<ZynkBackupPanel onChange={onChange} />);
  await screen.findByText(/We keep your backup for you/);
  expect(screen.getByText(/\$2\.99 a month or \$29 a year/)).toBeInTheDocument();
  expect(onChange).toHaveBeenLastCalledWith({ offered: true, soon: false, payHere: true, signedIn: false, on: false });
  // No code box until a code has been asked for.
  expect(screen.queryByLabelText('The code from the email')).not.toBeInTheDocument();
  expect(screen.getByText('Send me a code')).toBeDisabled();
  fireEvent.change(screen.getByLabelText('Your email address'), { target: { value: ' someone@example.com ' } });
  fireEvent.click(screen.getByText('Send me a code'));
  await screen.findByText(/a code is on its way/);
  expect(called('zynk_backup_send_code')).toEqual([{ email: 'someone@example.com' }]);
  // The code as it is typed from the email; Sign in waits for eight digits.
  const box = screen.getByLabelText('The code from the email');
  fireEvent.change(box, { target: { value: '1234 567' } });
  expect(screen.getByText('Sign in')).toBeDisabled();
  fireEvent.change(box, { target: { value: '1234 5678' } });
  app.zynk_backup_sign_in = () => { app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: { status: 'none', can_upload: false, can_download: false } }; return {}; };
  fireEvent.click(screen.getByText('Sign in'));
  await screen.findByText(/This account has no subscription yet/);
  expect(called('zynk_backup_sign_in')).toEqual([{ email: 'someone@example.com', code: '1234 5678' }]);
  expect(screen.getByText('someone@example.com')).toBeInTheDocument();
  // Signed in, and nothing can be stored yet: not "on".
  expect(onChange).toHaveBeenLastCalledWith({ offered: true, soon: false, payHere: true, signedIn: true, on: false });
  // Paying is on the payment company's page, in the browser.
  app.zynk_backup_pay_url = ({ plan }) => `https://pay.example/${plan}`;
  fireEvent.click(screen.getByText('$29 a year'));
  await screen.findByText(/The payment page is open in your browser/);
  expect(mockOpen).toHaveBeenCalledWith('https://pay.example/yearly');
  // Back from paying: coming back to the window is enough, and the line that asked for
  // the payment goes (2026-12-11: it stayed on a paid account).
  app.zynk_backup_state = { ...app.zynk_backup_state, account: active };
  fireEvent.focus(window);
  await screen.findByText(/Backup and Restore on this device now use Zynk Backup/);
  await waitFor(() => expect(screen.queryByText(/The payment page is open in your browser/)).not.toBeInTheDocument());
  expect(screen.getByText('On')).toBeInTheDocument();
  expect(screen.getByText(/Nothing is stored yet: press Backup/)).toBeInTheDocument();
  expect(screen.getByText(/Paid until January 9, 2027; it renews by itself/)).toBeInTheDocument();
  expect(screen.queryByText('$29 a year')).not.toBeInTheDocument();
  expect(onChange).toHaveBeenLastCalledWith({ offered: true, soon: false, payHere: true, signedIn: true, on: true });
});

// Seen in the trial of 2026-12-09: "Nothing is stored yet: press Backup" stood under
// "Backed up 27 memories", and "On" stood under a backup the service had refused.
test('after a backup or a restore is tried the panel asks again what the account holds', async () => {
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: active };
  const view = render(<ZynkBackupPanel stamp={0} />);
  await screen.findByText(/Nothing is stored yet: press Backup/);
  expect(called('zynk_backup_state').length).toBe(1);
  // A backup went up.
  const stored = Math.floor(new Date(2026, 11, 9, 15).getTime() / 1000);
  app.zynk_backup_state = { ...app.zynk_backup_state, account: { ...active, latest: { created_at: stored } } };
  view.rerender(<ZynkBackupPanel stamp={1} />);
  await screen.findByText(/The newest backup stored is from December 9, 2026/);
  // The subscription ended, and the next backup was refused.
  app.zynk_backup_state = { ...app.zynk_backup_state, account: { status: 'canceled', can_upload: false, can_download: true, restore_until: jan9, latest: { created_at: stored } } };
  view.rerender(<ZynkBackupPanel stamp={2} />);
  await screen.findByText(/The subscription has ended/);
  expect(screen.queryByText('On')).not.toBeInTheDocument();
  expect(called('zynk_backup_state').length).toBe(3);
  // Drawn again with nothing tried: not asked again.
  view.rerender(<ZynkBackupPanel stamp={2} />);
  expect(called('zynk_backup_state').length).toBe(3);
});

test('a wrong code is said in the words the service gave, and nothing else changes', async () => {
  app.zynk_backup_state = { available: true, signed_in: false, pay_here: true };
  render(<ZynkBackupPanel />);
  fireEvent.change(await screen.findByLabelText('Your email address'), { target: { value: 'someone@example.com' } });
  fireEvent.click(screen.getByText('Send me a code'));
  fireEvent.change(await screen.findByLabelText('The code from the email'), { target: { value: '00000000' } });
  app.zynk_backup_sign_in = new Error('That code is not right, or it has run out. Ask for a new one.');
  fireEvent.click(screen.getByText('Sign in'));
  expect(await screen.findByRole('status')).toHaveTextContent('That code is not right, or it has run out. Ask for a new one.');
  expect(screen.getByLabelText('The code from the email')).toHaveValue('00000000');
  expect(screen.getByText('Send another')).toBeInTheDocument();
});

test('an account that is paid says what is stored, and lets the card be changed or the plan cancelled', async () => {
  const stored = Math.floor(new Date(2026, 11, 9, 15).getTime() / 1000);
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: { ...active, latest: { created_at: stored }, ends_at_period_end: true } };
  app.zynk_backup_manage_url = 'https://billing.example/manage';
  render(<ZynkBackupPanel />);
  await screen.findByText(/The newest backup stored is from December 9, 2026/);
  expect(screen.getByText(/It is canceled and ends on January 9, 2027/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Change card or cancel'));
  await waitFor(() => expect(mockOpen).toHaveBeenCalledWith('https://billing.example/manage'));
  // Signing out.
  app.zynk_backup_sign_out = () => { app.zynk_backup_state = { available: true, signed_in: false, email: 'someone@example.com', pay_here: true }; return null; };
  fireEvent.click(screen.getByText('Sign out'));
  await screen.findByText('Send me a code');
  // The address is kept in the box for signing in again.
  expect(screen.getByLabelText('Your email address')).toHaveValue('someone@example.com');
});

test('a subscription that has ended says until when the last backup can be restored', async () => {
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: { status: 'canceled', can_upload: false, can_download: true, restore_until: jan9, latest: { created_at: jan9 - 86400 * 40 } } };
  render(<ZynkBackupPanel />);
  await screen.findByText(/The subscription has ended/);
  expect(screen.getByText(/Your last backup can still be restored until January 9, 2027/)).toBeInTheDocument();
  expect(screen.getByText('$2.99 a month')).toBeInTheDocument();
  expect(screen.getByText('Signed in')).toBeInTheDocument();
});

test('a build for the Play Store shows no price and no way to pay', async () => {
  app.zynk_backup_state = { available: true, signed_in: false, pay_here: false };
  const onChange = jest.fn();
  const view = render(<ZynkBackupPanel onChange={onChange} />);
  // A door for someone who already has it, not an offer.
  await screen.findByText(/Already have Zynk Backup\? Sign in with your email address/);
  expect(view.container).not.toHaveTextContent('$');
  expect(view.container).not.toHaveTextContent(/plan/i);
  expect(view.container).not.toHaveTextContent(/New here/);
  expect(onChange).toHaveBeenLastCalledWith({ offered: true, soon: false, payHere: false, signedIn: false, on: false });
  view.unmount();
  // Signed in to an account with nothing paid: it says so and offers only another look.
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: false, account: { status: 'none', can_upload: false, can_download: false } };
  const utils = render(<ZynkBackupPanel />);
  await screen.findByText(/This account has no subscription yet/);
  expect(utils.container).not.toHaveTextContent('$');
  expect(screen.getByText('Check again')).toBeInTheDocument();
  utils.unmount();
  // Paid on the website: on, with nothing about the card.
  app.zynk_backup_state = { ...app.zynk_backup_state, account: active };
  render(<ZynkBackupPanel />);
  await screen.findByText(/Backup and Restore on this device now use Zynk Backup/);
  expect(screen.queryByText('Change card or cancel')).not.toBeInTheDocument();
});

test('signed in, the Storage panel says the storage of your own is kept and not used', async () => {
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: active };
  app.get_api_keys = { R2_ENDPOINT: 'https://x.r2.cloudflarestorage.com', R2_ACCESS_KEY_ID: 'id', R2_SECRET_ACCESS_KEY: 'secret', R2_BUCKET: 'my-backups' };
  app.get_r2_config_status = { configured: true, zynk: true, offered: true };
  const onZynk = jest.fn();
  render(<CloudBackupSettings onZynk={onZynk} />);
  await screen.findByText(/the storage of your own below is kept and not used/);
  expect(screen.getByText('Set up')).toBeInTheDocument();
  expect(onZynk).toHaveBeenLastCalledWith({ offered: true, soon: false, payHere: true, signedIn: true, on: true });
  // A paired device signed this one in: the introduction is not played at it.
  expect(screen.queryByText('This is your cloud backup.')).not.toBeInTheDocument();
  expect(screen.queryByText(/Or use storage of your own, free/)).not.toBeInTheDocument();
  // A device that has storage of its own filled in still shows it.
  expect(screen.getByDisplayValue('my-backups')).toBeInTheDocument();
  expect(screen.queryByText(/Advanced: other storage/)).not.toBeInTheDocument();
});

test('signed in on a device with no storage of its own, nothing is said about one', async () => {
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: active };
  app.get_api_keys = {};
  app.get_r2_config_status = { configured: true, zynk: true, offered: true };
  render(<CloudBackupSettings />);
  await screen.findByText(/Backup and Restore on this device now use Zynk Backup/);
  expect(screen.queryByText(/the storage of your own below is kept and not used/)).not.toBeInTheDocument();
  expect(screen.queryByText('Free Beta')).not.toBeInTheDocument();
});

// "Set up" means a backup pressed now has somewhere to go (trial of 2026-12-09: it said
// "Set up" over "This account has no subscription yet, so nothing can be stored").
test('signed in with nothing paid, the Storage panel does not call itself set up, even with storage of your own', async () => {
  app.zynk_backup_state = { available: true, signed_in: true, email: 'someone@example.com', pay_here: true, account: { status: 'none', can_upload: false, can_download: false } };
  app.get_api_keys = { R2_ENDPOINT: 'https://x.r2.cloudflarestorage.com', R2_ACCESS_KEY_ID: 'id', R2_SECRET_ACCESS_KEY: 'secret', R2_BUCKET: 'my-backups' };
  render(<CloudBackupSettings />);
  await screen.findByText(/This account has no subscription yet/);
  expect(screen.getByText('Not set up')).toBeInTheDocument();
  expect(screen.queryByText('Set up')).not.toBeInTheDocument();
});

// Matt, 2026-12-09: "I don't want any reference to any kind of free way to do this."
test('offered and not signed in, nothing calls other storage free: its settings are behind one closed line', async () => {
  app.zynk_backup_state = { available: true, signed_in: false, pay_here: true };
  app.get_api_keys = {};
  app.get_r2_config_status = { configured: false, zynk: false, offered: true };
  render(<CloudBackupSettings />);
  // The introduction plays by itself the first time, and speaks of Zynk Backup alone.
  await screen.findByText('This is your cloud backup.');
  fireEvent.click(screen.getByLabelText('Pause'));
  for (let i = 0; i < 6; i += 1) fireEvent.click(screen.getByLabelText('Next screen'));
  expect(screen.getByTestId('intro-words')).toHaveTextContent('With Zynk Backup we store it for you, for $2.99 a month or $29 a year. Nothing to set up.');
  fireEvent.click(screen.getByLabelText('Close the introduction'));
  const page = document.body.textContent;
  expect(page).not.toMatch(/free|two ways|Cloudflare|storage of your own/i);
  expect(screen.queryByText('Free Beta')).not.toBeInTheDocument();
  expect(screen.queryByPlaceholderText('Access Key ID')).not.toBeInTheDocument();
  expect(screen.queryByText(/Setup steps/)).not.toBeInTheDocument();
  expect(screen.getByText('Not set up')).toBeInTheDocument();
  // The settings are still there for whoever opens the line, with no word about cost.
  fireEvent.click(screen.getByText(/Advanced: other storage/));
  expect(screen.getByPlaceholderText('Access Key ID')).toBeInTheDocument();
  expect(screen.getByText(/Setup steps/)).toBeInTheDocument();
  expect(screen.getByText('Other storage: a Cloudflare R2 bucket you set up yourself.')).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/free/i);
});

test('a note from the app is shown: the device was signed out elsewhere', async () => {
  app.zynk_backup_state = { available: true, signed_in: false, email: 'someone@example.com', pay_here: true, note: 'This device is no longer signed in to Zynk Backup. Sign in again.' };
  render(<ZynkBackupPanel />);
  expect(await screen.findByRole('status')).toHaveTextContent('This device is no longer signed in to Zynk Backup. Sign in again.');
  expect(screen.getByLabelText('Your email address')).toHaveValue('someone@example.com');
});

// Before the service opens to everyone (Matt, 2026-12-11): greyed, with one line.
test('under the greyed box the Storage card says who will keep the backup and where it goes until then', async () => {
  app.zynk_backup_state = { available: true, open: false, signed_in: false, email: null, pay_here: true };
  render(<CloudBackupSettings />);
  await screen.findByText('Opens with version 1.0.');
  expect(await screen.findByText(/Zynk Backup, where ContainAI keeps the backup for you, opens with version 1\.0\. Until then a backup goes to storage of your own/)).toBeInTheDocument();
  expect(screen.queryByText(/a free account/)).not.toBeInTheDocument();
});

test('before it opens the box is greyed with one line, and an invited person signs in to a free account', async () => {
  app.zynk_backup_state = { available: true, open: false, signed_in: false, email: null, pay_here: true };
  const onChange = jest.fn();
  render(<ZynkBackupPanel onChange={onChange} />);
  await screen.findByText('Opens with version 1.0.');
  // Nothing to type into, no price, and to the rest of the panel it is not there.
  expect(screen.queryByLabelText('Your email address')).not.toBeInTheDocument();
  expect(screen.queryByText(/\$2\.99/)).not.toBeInTheDocument();
  expect(onChange).toHaveBeenLastCalledWith({ offered: false, soon: true, payHere: false, signedIn: false, on: false });
  // Nothing was asked of the service but what this device already knows.
  expect(mockInvoke.mock.calls.map((c) => c[0])).toEqual(['zynk_backup_state']);

  fireEvent.click(screen.getByText('I have an invitation'));
  expect(screen.getByText(/Invited to try Zynk Backup before it opens/)).toBeInTheDocument();
  expect(screen.queryByText(/\$2\.99/)).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Your email address'), { target: { value: 'someone@example.com' } });
  fireEvent.click(screen.getByText('Send me a code'));
  fireEvent.change(await screen.findByLabelText('The code from the email'), { target: { value: '1234 5678' } });
  app.zynk_backup_sign_in = () => {
    app.zynk_backup_state = { available: true, open: false, signed_in: true, email: 'someone@example.com', pay_here: true, account: { status: 'free', can_upload: true, can_download: true, latest: null } };
  };
  fireEvent.click(screen.getByText('Sign in'));
  await screen.findByText(/Backup and Restore on this device now use Zynk Backup/);
  expect(screen.getByText(/This account is free/)).toBeInTheDocument();
  expect(onChange).toHaveBeenLastCalledWith({ offered: true, soon: false, payHere: true, signedIn: true, on: true });
});

test('someone not invited is told it is not open yet, in the service\'s own words', async () => {
  app.zynk_backup_state = { available: true, open: false, signed_in: false, email: null, pay_here: true };
  render(<ZynkBackupPanel />);
  fireEvent.click(await screen.findByText('I have an invitation'));
  fireEvent.change(screen.getByLabelText('Your email address'), { target: { value: 'stranger@example.com' } });
  app.zynk_backup_send_code = new Error('Zynk Backup is not open yet. It opens with Zynkbot version 1.0.');
  fireEvent.click(screen.getByText('Send me a code'));
  expect(await screen.findByRole('status')).toHaveTextContent('Zynk Backup is not open yet. It opens with Zynkbot version 1.0.');
});

