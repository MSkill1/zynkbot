import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import CloudBackupSettings from './CloudBackupSettings';

const mockInvoke = jest.fn();
const mockConfirm = jest.fn(async () => false);
let check;
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: jest.fn() }));
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: (...a) => mockConfirm(...a) }));

beforeEach(() => {
  localStorage.clear();
  mockInvoke.mockReset(); mockConfirm.mockClear();
  check = async () => {};
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'get_api_keys') return { R2_ENDPOINT: 'https://x.r2.cloudflarestorage.com', R2_ACCESS_KEY_ID: 'id', R2_SECRET_ACCESS_KEY: 'secret', R2_BUCKET: 'my-backups' };
    if (cmd === 'check_r2_key') return check();
    if (cmd === 'get_zynksync_peers') return [{ is_online: true }];
    return {};
  });
});

const save = async () => {
  render(<CloudBackupSettings />);
  await screen.findByDisplayValue('my-backups');
  fireEvent.click(screen.getByText('Save'));
};
const called = (cmd) => mockInvoke.mock.calls.some((c) => c[0] === cmd);

test('the steps open from the panel and name the permission Cloudflare offers', async () => {
  render(<CloudBackupSettings />);
  await screen.findByDisplayValue('my-backups');
  fireEvent.click(screen.getByText(/Setup steps/));
  for (let i = 0; i < 3; i += 1) fireEvent.click(screen.getByText('Next'));
  expect(screen.getByText('Object Read & Write')).toBeInTheDocument();
  // The fifth step holds the panel's own boxes and Save.
  fireEvent.click(screen.getByText('Next'));
  expect(screen.getAllByDisplayValue('https://x.r2.cloudflarestorage.com').length).toBe(2);
  expect(screen.getAllByText('Save').length).toBe(1);
});

// Matt, 2026-12-08: the introduction plays by itself once, where nothing is set up yet.
test('the introduction plays by itself the first time, where no storage is set up, and not again', async () => {
  mockInvoke.mockImplementation(async (cmd) => (cmd === 'get_api_keys' ? {} : {}));
  const view = render(<CloudBackupSettings />);
  await screen.findByText('This is your cloud backup.');
  fireEvent.click(screen.getByLabelText('Close the introduction'));
  expect(screen.queryByText('This is your cloud backup.')).toBeNull();
  view.unmount();
  render(<CloudBackupSettings />);
  await waitFor(() => expect(called('get_api_keys')).toBe(true));
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.queryByText('This is your cloud backup.')).toBeNull();
  fireEvent.click(screen.getByText(/Play the introduction/));
  expect(screen.getByText('This is your cloud backup.')).toBeInTheDocument();
});

test('with storage set up, the introduction does not play by itself', async () => {
  render(<CloudBackupSettings />);
  await screen.findByDisplayValue('my-backups');
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.queryByText('This is your cloud backup.')).toBeNull();
});

// KI-148: a token made read-only was saved, sent to every device, and stopped their backups.
test('a key Cloudflare refuses is said at Save and is not offered to the other devices', async () => {
  // The app's commands fail with plain text, not an Error.
  check = () => Promise.reject('Cloudflare accepted this key, but the key is not allowed to write to the bucket "my-backups".'); // eslint-disable-line prefer-promise-reject-errors
  await save();
  await screen.findByText(/Saved, but the key does not work yet\. Cloudflare accepted this key, but the key is not allowed to write/);
  expect(called('set_api_key')).toBe(true);
  expect(called('get_zynksync_peers')).toBe(false);
  expect(mockConfirm).not.toHaveBeenCalled();
});

test('a key that works is saved and offered to the other devices', async () => {
  await save();
  await waitFor(() => expect(mockConfirm).toHaveBeenCalled());
  expect(called('check_r2_key')).toBe(true);
  expect(screen.queryByText(/does not work yet/)).toBeNull();
});

// Matt, 2026-12-21: a beta tester should "get their code, and start using backup immediately
// without friction". Before Zynk Backup opens to everyone, the page had led a device with
// no storage of its own to the ten-minute setup at Cloudflare.
const R2 = { R2_ENDPOINT: 'https://x.r2.cloudflarestorage.com', R2_ACCESS_KEY_ID: 'id', R2_SECRET_ACCESS_KEY: 'secret', R2_BUCKET: 'my-backups' };
const beforeOpening = (keys = {}) => mockInvoke.mockImplementation(async (cmd) => {
  if (cmd === 'get_api_keys') return keys;
  if (cmd === 'zynk_backup_state') return { available: true, open: false, signed_in: false, pay_here: true };
  if (cmd === 'get_r2_config_status') return { configured: Boolean(keys.R2_ENDPOINT), zynk: false };
  return {};
});

test('before Zynk Backup opens, a new tester is told of Zynk Backup, and the introduction ends on its sign-in', async () => {
  beforeOpening();
  render(<CloudBackupSettings />);
  await screen.findByText('This is your cloud backup.');
  await screen.findByText('Beta testers: try Zynk Backup now');
  fireEvent.click(screen.getByLabelText('Pause'));
  const seen = [];
  while (screen.queryByTestId('intro-words')) {
    seen.push(screen.getByTestId('intro-words').textContent);
    fireEvent.click(screen.getByLabelText('Next screen'));
  }
  expect(seen).toContain('During the beta, Zynk Backup stores it for you, free. Nothing to set up.');
  expect(seen.join(' ')).not.toMatch(/Cloudflare|fiddly|ten minutes/);
  expect(screen.queryByText('Show me the steps')).toBeNull();
  // The closing button opens the sign-in of the greyed box.
  expect(screen.queryByLabelText('Your email address')).toBeNull();
  fireEvent.click(screen.getByText('Use Zynk Backup'));
  expect(screen.queryByText('Ready when you are.')).toBeNull();
  expect(await screen.findByLabelText('Your email address')).toBeInTheDocument();
  expect(screen.getByText(/Testing the beta\? Zynk Backup is free for you\./)).toBeInTheDocument();
});

// Matt, 2026-12-21: "can we just get rid of that? All of the secret keys and stuff?"
test('before Zynk Backup opens, the page names it, and a new device is offered no storage of its own', async () => {
  beforeOpening();
  localStorage.setItem('zynk_backup_intro_seen', '1');
  render(<CloudBackupSettings />);
  await screen.findByText('Beta testers: try Zynk Backup now');
  expect(screen.getByText(/Zynk Backup, where ContainAI keeps the backup for you, is not open yet\. Beta testers can use it now for free\./)).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/Until then a backup goes to storage of your own|ten minutes|Cloudflare/);
  expect(screen.queryByText('Endpoint URL')).toBeNull();
  expect(screen.queryByText(/Setup steps/)).toBeNull();
  // No line leads to them any more.
  expect(screen.queryByText(/other storage/i)).toBeNull();
  expect(screen.queryByPlaceholderText('Access Key ID')).toBeNull();
  // The key that locks the backup is part of Zynk Backup too, and stays.
  expect(screen.getByText('The key.')).toBeInTheDocument();
});

test('before Zynk Backup opens, a device with storage of its own shows it until it is signed in', async () => {
  beforeOpening(R2);
  render(<CloudBackupSettings />);
  await screen.findByDisplayValue('my-backups');
  await screen.findByText('Beta testers: try Zynk Backup now');
  await new Promise((r) => setTimeout(r, 20));
  // No introduction by itself, the boxes in the open, and no closed line.
  expect(screen.queryByText('This is your cloud backup.')).toBeNull();
  expect(screen.getByText('Endpoint URL')).toBeInTheDocument();
  expect(screen.queryByText(/Advanced: other storage/)).toBeNull();
  expect(screen.getByText(/Setup steps/)).toBeInTheDocument();
  expect(screen.getByText('Set up')).toBeInTheDocument();
});

// A signed-in device asks the service what its account is before it knows that it is signed
// in. Until 2026-12-21 the Cloudflare boxes stood on the page for that moment.
test('nothing of a storage of one\'s own is drawn before the Zynk Backup state is known', async () => {
  let answer;
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'get_api_keys') return { R2_ENDPOINT: 'https://x.r2.cloudflarestorage.com', R2_ACCESS_KEY_ID: 'id', R2_SECRET_ACCESS_KEY: 'secret', R2_BUCKET: 'my-backups' };
    if (cmd === 'zynk_backup_state') return new Promise((r) => { answer = r; });
    return {};
  });
  render(<CloudBackupSettings />);
  await waitFor(() => expect(called('get_api_keys')).toBe(true));
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.queryByText('Endpoint URL')).toBeNull();
  expect(document.body.textContent).not.toMatch(/Cloudflare/);
  // The service answers that this device is signed in: still nothing of them.
  answer({ available: true, signed_in: true, email: 'someone@example.com', account: { status: 'free', can_upload: true, can_download: true } });
  await screen.findByText(/Backup and Restore on this device now use Zynk Backup/);
  expect(screen.queryByText('Endpoint URL')).toBeNull();
  expect(screen.queryByDisplayValue('my-backups')).toBeNull();
});

// Matt, 2026-12-21: "show the free beta screens instead". A tester who is signed in before
// the paid service opens was played the paid service's screens, with its price, under a
// box that says "This account is free."
test('before Zynk Backup opens, a tester who is signed in is played the beta introduction, with no price', async () => {
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'get_api_keys') return {};
    if (cmd === 'zynk_backup_state') return { available: true, open: false, signed_in: true, pay_here: true, email: 'someone@example.com', account: { status: 'free', can_upload: true, can_download: true } };
    if (cmd === 'get_r2_config_status') return { configured: true, zynk: true };
    return {};
  });
  render(<CloudBackupSettings />);
  await screen.findByText(/This account is free\./);
  fireEvent.click(screen.getByText(/Play the introduction/));
  fireEvent.click(await screen.findByLabelText('Pause'));
  const seen = [];
  while (screen.queryByTestId('intro-words')) {
    seen.push(screen.getByTestId('intro-words').textContent);
    fireEvent.click(screen.getByLabelText('Next screen'));
  }
  expect(seen).toContain('During the beta, Zynk Backup stores it for you, free. Nothing to set up.');
  expect(seen.join(' ')).not.toMatch(/\$3|\$30|Cloudflare/);
  // Signed in already: the last button closes the introduction and opens no sign-in.
  fireEvent.click(screen.getByText('Use Zynk Backup'));
  expect(screen.queryByText('Ready when you are.')).toBeNull();
  expect(screen.queryByLabelText('Your email address')).toBeNull();
});

