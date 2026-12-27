import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import MemoryManagerModal from './MemoryManagerModal';

// Backup, Restore and the key window of the Memory Manager, where they meet Zynk Backup
// (2026-12-09). The Storage panel itself is stood in for: it shows what it was handed
// and lets the test say "a person signed in here".
const mockInvoke = jest.fn();
const mockConfirm = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: jest.fn() }));
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: (...a) => mockConfirm(...a) }));
jest.mock('./MemoryReportModal', () => () => null);
jest.mock('./MemoryGraphModal', () => () => null);
jest.mock('./CloudBackupSettings', () => function Storage({ stamp, onZynk }) {
  return (
    <div data-testid="storage">
      tried {stamp}
      <button onClick={() => onZynk({ offered: true, payHere: true, signedIn: true, on: true })}>sign in there</button>
    </div>
  );
});

let app;
beforeEach(() => {
  localStorage.clear();
  mockInvoke.mockReset();
  // The test runner clears what a stand-in answers before every test: say it again.
  mockConfirm.mockReset(); mockConfirm.mockImplementation(async () => true);
  app = {
    get_backup_key_status: { key: 'k'.repeat(64), acknowledged: true },
    get_r2_config_status: { configured: false, zynk: false, offered: false },
    list_memories: [], get_namespaces: [], list_requested_memory_ids: [],
  };
  mockInvoke.mockImplementation(async (cmd, args) => {
    const answer = app[cmd];
    if (answer instanceof Error) throw answer.message;
    return typeof answer === 'function' ? answer(args) : (answer ?? {});
  });
});
const called = (cmd) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).length;
const open = async () => {
  render(<MemoryManagerModal isOpen userId="u1" onClose={() => {}} />);
  await waitFor(() => expect(called('get_backup_key_status')).toBeGreaterThan(0));
};

// Until 2026-12-09 this was "R2 backup not configured — add R2_ENDPOINT in Settings → API Keys".
test('Backup with nothing set up says where to go, and nothing is sent', async () => {
  await open();
  fireEvent.click(screen.getByText('☁ Backup'));
  await screen.findByText('Cloud backup is not set up on this device. Tap Storage above and add the storage details.');
  expect(called('backup_memories_to_r2')).toBe(0);
});

test('where Zynk Backup is offered, Backup and Restore with nothing set up name it, and no other way', async () => {
  app.get_r2_config_status = { configured: false, zynk: false, offered: true };
  await open();
  fireEvent.click(screen.getByText('☁ Backup'));
  await screen.findByText('Cloud backup is not set up on this device. Tap Storage above, then sign in to Zynk Backup.');
  fireEvent.click(screen.getByText('Restore'));
  await screen.findByText('Cloud backup is not set up on this device. Tap Storage above, then sign in to Zynk Backup. Or pair this device with one that has your memories.');
  expect(called('backup_memories_to_r2') + called('restore_memories_from_r2')).toBe(0);
  expect(mockConfirm).not.toHaveBeenCalled();
});

// Seen in the trial of 2026-12-09: the Storage panel went on saying "Nothing is stored
// yet" after a backup, and "On" after a backup the service had refused.
test('the Storage panel is told after every backup or restore that was tried, refused or not', async () => {
  app.get_r2_config_status = { configured: true, zynk: true, offered: true };
  app.backup_memories_to_r2 = { message: 'Backed up 27 memories' };
  await open();
  fireEvent.click(screen.getByText(/^Storage/));
  expect(screen.getByTestId('storage')).toHaveTextContent('tried 0');
  fireEvent.click(screen.getByText('☁ Backup'));
  await screen.findByText('Backed up 27 memories');
  expect(screen.getByTestId('storage')).toHaveTextContent('tried 1');
  // A backup the service turns down: what it said is shown, and the panel asks again.
  app.backup_memories_to_r2 = new Error('Zynk Backup is not active for this account, so nothing new can be stored.');
  fireEvent.click(screen.getByText('☁ Backup'));
  await screen.findByText('Zynk Backup is not active for this account, so nothing new can be stored.');
  expect(screen.getByTestId('storage')).toHaveTextContent('tried 2');
  app.restore_memories_from_r2 = { message: 'Restored 27 memories' };
  fireEvent.click(screen.getByText('Restore'));
  await screen.findByText('Restored 27 memories');
  expect(screen.getByTestId('storage')).toHaveTextContent('tried 3');
});

// Seen in the trial of 2026-12-09: signed in a moment before, the key window still said
// "min 8 characters" and "set up Storage again".
test('the key window words a passphrase for Zynk Backup as soon as the device is signed in', async () => {
  app.get_backup_key_status = { key: 'k'.repeat(64), acknowledged: false };
  await open();
  fireEvent.click(screen.getByText(/^Storage/));
  // Not signed in: the words for storage of your own.
  fireEvent.click(screen.getByText('☁ Backup'));
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
  expect(screen.getByPlaceholderText('Passphrase (min 8 characters)')).toBeInTheDocument();
  expect(screen.getByTestId('passphrase-how')).toHaveTextContent('set up Storage again');
  fireEvent.click(screen.getByText('Cancel'));
  // The person signs in under Storage; the key window opened next knows.
  fireEvent.click(screen.getByText('sign in there'));
  app.get_r2_config_status = { configured: true, zynk: true, offered: true };
  fireEvent.click(screen.getByText('☁ Backup'));
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
  expect(await screen.findByPlaceholderText('Passphrase (at least four words)')).toBeInTheDocument();
  expect(screen.getByTestId('passphrase-how')).toHaveTextContent('sign in to Zynk Backup under Storage');
  expect(screen.getByTestId('passphrase-how')).toHaveTextContent('a passphrase is at least four words');
});

test('signed in on a paired device and Storage never opened here, the key window still knows', async () => {
  app.get_backup_key_status = { key: 'k'.repeat(64), acknowledged: false };
  app.get_r2_config_status = { configured: true, zynk: true, offered: true };
  await open();
  fireEvent.click(screen.getByText('☁ Backup'));
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
  expect(await screen.findByPlaceholderText('Passphrase (at least four words)')).toBeInTheDocument();
});
