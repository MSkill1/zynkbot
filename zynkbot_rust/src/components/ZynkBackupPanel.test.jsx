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
  expect(onChange).toHaveBeenLastCalledWith(false);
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
  expect(onChange).toHaveBeenLastCalledWith(true);
  // Paying is on the payment company's page, in the browser.
  app.zynk_backup_pay_url = ({ plan }) => `https://pay.example/${plan}`;
  fireEvent.click(screen.getByText('$29 a year'));
  await screen.findByText(/The payment page is open in your browser/);
  expect(mockOpen).toHaveBeenCalledWith('https://pay.example/yearly');
  // Back from paying.
  app.zynk_backup_state = { ...app.zynk_backup_state, account: active };
  fireEvent.click(screen.getByText('Check again'));
  await screen.findByText(/Backup and Restore on this device now use Zynk Backup/);
  expect(screen.getByText('On')).toBeInTheDocument();
  expect(screen.getByText(/Nothing is stored yet: press Backup/)).toBeInTheDocument();
  expect(screen.getByText(/Paid until January 9, 2027; it renews by itself/)).toBeInTheDocument();
  expect(screen.queryByText('$29 a year')).not.toBeInTheDocument();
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
  expect(screen.getByText(/It is cancelled and ends on January 9, 2027/)).toBeInTheDocument();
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
  const view = render(<ZynkBackupPanel />);
  await screen.findByText(/We keep your backup for you/);
  expect(view.container).not.toHaveTextContent('$');
  expect(view.container).not.toHaveTextContent(/plan/i);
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
  app.get_api_keys = {};
  localStorage.setItem('zynk_backup_intro_seen', '1');
  render(<CloudBackupSettings />);
  await screen.findByText(/the storage of your own below is kept and not used/);
  expect(screen.getByText('Set up')).toBeInTheDocument();
});

test('a note from the app is shown: the device was signed out elsewhere', async () => {
  app.zynk_backup_state = { available: true, signed_in: false, email: 'someone@example.com', pay_here: true, note: 'This device is no longer signed in to Zynk Backup. Sign in again.' };
  render(<ZynkBackupPanel />);
  expect(await screen.findByRole('status')).toHaveTextContent('This device is no longer signed in to Zynk Backup. Sign in again.');
  expect(screen.getByLabelText('Your email address')).toHaveValue('someone@example.com');
});
