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
