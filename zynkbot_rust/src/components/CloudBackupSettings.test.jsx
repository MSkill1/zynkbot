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

test('the steps name the permission Cloudflare offers', () => {
  render(<CloudBackupSettings />);
  expect(screen.getByText('Object Read & Write')).toBeInTheDocument();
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
