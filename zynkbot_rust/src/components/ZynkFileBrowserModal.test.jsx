// The shared-files window of ZynkLink on a phone (2026-12-29): the lines that say in words how
// to pick several files, and "+ Add Pictures", which opens the phone's photo picker and
// puts what was chosen into the shared folder. The phone and the backend are stood in for.
import React from 'react';
import { render, screen, act, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import ZynkFileBrowserModal from './ZynkFileBrowserModal';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }));
jest.mock('@tauri-apps/plugin-dialog', () => ({ open: () => Promise.resolve(null), save: () => Promise.resolve(null) }));

const file = (name) => ({ relative_path: name, file_size: 1200, last_modified: '2026-12-01T10:00:00Z' });
let files;
const pass = async () => { await act(async () => { for (let i = 0; i < 20; i++) await Promise.resolve(); }); };
const show = async (props = {}) => {
  render(<ZynkFileBrowserModal isOpen onClose={() => {}} shareId="s1" deviceId="phone" localDeviceId="phone" shareName="Files from this device" userId="u-sam" {...props} />);
  await pass();
};

beforeEach(() => {
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  files = [file('notes.txt'), file('plan.pdf')];
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd) => (cmd === 'list_shared_files' ? { files } : undefined));
  window.AndroidPaths = { pickFile: jest.fn(), pickPicturesIntoShare: jest.fn(), getShareDir: () => '/share' };
});
afterEach(() => { delete window.AndroidPaths; jest.restoreAllMocks(); });

const HINT_PICK = 'With + Add Files: to pick several, hold down on the first file, then tap the others.';
const HINT_ACT = 'To act on several files, tap Select or hold down on a file.';

test("a phone's own folder says in words how to pick several, and both buttons are there", async () => {
  await show();
  expect(screen.getByText('+ Add Files')).toBeInTheDocument();
  expect(screen.getByText('+ Add Pictures')).toBeInTheDocument();
  expect(screen.getByText(HINT_PICK)).toBeInTheDocument();
  expect(screen.getByText(HINT_ACT)).toBeInTheDocument();
  // While files are being ticked the lines step aside for the bar of actions.
  fireEvent.click(screen.getByText('Select'));
  expect(screen.queryByText(HINT_ACT)).toBeNull();
  expect(screen.getByText('0 selected')).toBeInTheDocument();
});

test('"+ Add Pictures" opens the photo picker, then the folder is read again and the count is said', async () => {
  await show();
  fireEvent.click(screen.getByText('+ Add Pictures'));
  expect(window.AndroidPaths.pickPicturesIntoShare).toHaveBeenCalledTimes(1);
  expect(window.AndroidPaths.pickFile).not.toHaveBeenCalled();
  // The phone copies three pictures and tells the page.
  files = [...files, file('a.jpg'), file('b.jpg'), file('c.jpg')];
  await act(async () => { window.__zfpResolve('3'); });
  await pass();
  expect(mockInvoke).toHaveBeenCalledWith('scan_shared_directory', { shareId: 's1', maxFiles: 1000 });
  expect(screen.getByText('✓ 3 pictures added')).toBeInTheDocument();
  expect(screen.getByText('5 files')).toBeInTheDocument();
});

test('"+ Add Files" still opens the file picker, and a picker closed without a choice says nothing', async () => {
  await show();
  fireEvent.click(screen.getByText('+ Add Files'));
  expect(window.AndroidPaths.pickFile).toHaveBeenCalledTimes(1);
  expect(window.AndroidPaths.pickPicturesIntoShare).not.toHaveBeenCalled();
  await act(async () => { window.__zfpReject('cancelled'); });
  await pass();
  expect(screen.queryByText(/added/)).toBeNull();
  expect(screen.queryByText(/✗/)).toBeNull();
});

test("another device's folder on a phone has the line about Select only, and no add buttons", async () => {
  await show({ deviceId: 'desk' });
  expect(screen.queryByText('+ Add Files')).toBeNull();
  expect(screen.queryByText('+ Add Pictures')).toBeNull();
  expect(screen.queryByText(HINT_PICK)).toBeNull();
  expect(screen.getByText(HINT_ACT)).toBeInTheDocument();
});

test('with one file there is nothing to pick several of, so the line about Select is not shown', async () => {
  files = [file('notes.txt')];
  await show({ deviceId: 'desk' });
  expect(screen.queryByText(HINT_ACT)).toBeNull();
});

test('a computer keeps its tooltips and shows neither line', async () => {
  delete window.AndroidPaths;
  await show();
  expect(screen.queryByText(HINT_PICK)).toBeNull();
  expect(screen.queryByText(HINT_ACT)).toBeNull();
  expect(screen.getByText('Select')).toBeInTheDocument();
});
