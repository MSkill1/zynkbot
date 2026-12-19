import React from 'react';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import SealedCopy from './SealedCopy';

// Matt, 2026-12-18, on the phone: "what it opened only allowed me to send it somewhere. I
// actually couldn't have saved it anywhere". A phone now offers two things to do with a sealed
// file: Save on this phone (Android's own Save screen) and Send it (the share sheet).
const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/plugin-dialog', () => ({ open: jest.fn() }));

const MADE = { file_name: 'Supper-2026-12-18.zynkseal.json', text: '{"format":"zynkbot-seal/1"}' };

beforeEach(() => {
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'seal_thread') return MADE;
    throw new Error('unexpected ' + cmd);
  });
});
afterEach(() => { delete window.AndroidPaths; delete window.__zsvResolve; delete window.__zsvReject; });

const onAPhone = (extra = {}) => {
  window.AndroidPaths = { saveTextFile: jest.fn(() => true), shareTextFile: jest.fn(() => true), ...extra };
};
const seal = async () => {
  render(<SealedCopy sessionId="s1" userId="u" />);
  fireEvent.click(screen.getByRole('button', { name: 'Export a sealed copy' }));
  await screen.findByText('✓ Sealed. Save it on this phone, or send it.');
};

test('on a phone, sealing offers Save on this phone and Send it, and sends nothing by itself', async () => {
  onAPhone();
  await seal();
  expect(screen.getByRole('button', { name: 'Save on this phone' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Send it' })).toBeInTheDocument();
  expect(window.AndroidPaths.shareTextFile).not.toHaveBeenCalled();
  expect(window.AndroidPaths.saveTextFile).not.toHaveBeenCalled();
});

test('Save on this phone hands the file to the Save screen and says the name it was saved under', async () => {
  onAPhone();
  await seal();
  fireEvent.click(screen.getByRole('button', { name: 'Save on this phone' }));
  expect(window.AndroidPaths.saveTextFile).toHaveBeenCalledWith(MADE.file_name, MADE.text);
  await act(async () => { window.__zsvResolve('Supper-2026-12-18.zynkseal.json'); });
  expect(await screen.findByText('✓ Saved on this phone as Supper-2026-12-18.zynkseal.json.')).toBeInTheDocument();
  // Saved, it can still be sent: the same sealed file, to a second place.
  fireEvent.click(screen.getByRole('button', { name: 'Send it' }));
  expect(window.AndroidPaths.shareTextFile).toHaveBeenCalledWith(MADE.file_name, MADE.text, 'application/json', 'Sealed copy of a conversation');
  expect(screen.getByText('✓ Sealed. Choose where to send it.')).toBeInTheDocument();
});

test('backing out of the Save screen is no error, and the two buttons stay', async () => {
  onAPhone();
  await seal();
  fireEvent.click(screen.getByRole('button', { name: 'Save on this phone' }));
  await act(async () => { window.__zsvReject('cancelled'); });
  expect(screen.getByText('✓ Sealed. Save it on this phone, or send it.')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Save on this phone' })).toBeInTheDocument();
});

test('a place that could not be written to says so', async () => {
  onAPhone();
  await seal();
  fireEvent.click(screen.getByRole('button', { name: 'Save on this phone' }));
  await act(async () => { window.__zsvReject('failed'); });
  expect(screen.getByText('✗ The sealed copy could not be saved there.')).toBeInTheDocument();
});

test('another conversation starts clean: the sealed file of the last one is not on offer', async () => {
  onAPhone();
  const { rerender } = render(<SealedCopy sessionId="s1" userId="u" />);
  fireEvent.click(screen.getByRole('button', { name: 'Export a sealed copy' }));
  await screen.findByRole('button', { name: 'Send it' });
  rerender(<SealedCopy sessionId="s2" userId="u" />);
  expect(screen.queryByRole('button', { name: 'Send it' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Save on this phone' })).not.toBeInTheDocument();
});

test('on a computer the file is written to the seals folder, with no phone buttons', async () => {
  mockInvoke.mockImplementation(async (cmd) => (cmd === 'seal_thread'
    ? { file_name: 'Supper-2026-12-18.zynkseal.json', folder: '/home/sam/Documents/Zynkbot/seals' } : null));
  render(<SealedCopy sessionId="s1" userId="u" />);
  fireEvent.click(screen.getByRole('button', { name: 'Export a sealed copy' }));
  expect(await screen.findByText(/✓ Saved as Supper-2026-12-18\.zynkseal\.json in \/home\/sam\/Documents\/Zynkbot\/seals\./)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Save on this phone' })).not.toBeInTheDocument();
});

test('the explanation says what the seal does not prove', () => {
  render(<SealedCopy sessionId="s1" userId="u" />);
  expect(screen.getByText(/It does not prove the date to anyone else\. For that, send the file to someone the same day\./)).toBeInTheDocument();
});

// Matt, 2026-12-18, on the phone with the two buttons built: "When I tried to export, it just
// flashed and didn't bring up a selection for send or save." The log showed the copy sealed
// each time. The buttons were drawn under the block's last line, and the block opens with that
// last line at the bottom edge of the screen. So: what a press brings stands directly under
// the button that was pressed, above the long explanation, and is brought into view.
const before = (a, b) => !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

test('what sealing brings stands under the Export button, above the explanation, and is brought into view', async () => {
  const shown = jest.fn();
  const had = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function (how) { shown(this.getAttribute('data-testid'), how); };
  try {
    onAPhone();
    await seal();
    const exportButton = screen.getByRole('button', { name: 'Export a sealed copy' });
    const result = screen.getByTestId('sealed-result');
    const explanation = screen.getByText(/A sealed copy is a file with the text of this conversation/);
    expect(before(exportButton, result)).toBe(true);
    expect(before(result, explanation)).toBe(true);
    // The sentence that says what the two buttons are comes before them.
    expect(before(screen.getByText('✓ Sealed. Save it on this phone, or send it.'), screen.getByRole('button', { name: 'Save on this phone' }))).toBe(true);
    expect(result).toContainElement(screen.getByRole('button', { name: 'Send it' }));
    await waitFor(() => expect(shown).toHaveBeenCalledWith('sealed-result', expect.objectContaining({ block: 'nearest' })));
  } finally {
    Element.prototype.scrollIntoView = had;
  }
});

test('on a computer too, where the file went is said under the Export button', async () => {
  mockInvoke.mockImplementation(async (cmd) => (cmd === 'seal_thread'
    ? { file_name: 'Supper-2026-12-18.zynkseal.json', folder: '/home/sam/Documents/Zynkbot/seals' } : null));
  render(<SealedCopy sessionId="s1" userId="u" />);
  fireEvent.click(screen.getByRole('button', { name: 'Export a sealed copy' }));
  const line = await screen.findByText(/✓ Saved as Supper-2026-12-18\.zynkseal\.json/);
  expect(before(line, screen.getByText(/A sealed copy is a file with the text of this conversation/))).toBe(true);
  expect(screen.getByTestId('sealed-result')).toContainElement(screen.getByRole('button', { name: 'Show the folder' }));
});

test('what a check found stands under the Check link, and leaves the sealed file on offer', async () => {
  const shown = jest.fn();
  const had = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function () { shown(this.getAttribute('data-testid')); };
  try {
    onAPhone({ pickDocuments: jest.fn(() => { window.__pickFilesResolve(['content://picked/1']); }), readFileText: jest.fn(() => '{"format":"zynkbot-seal/1"}') });
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === 'seal_thread') return MADE;
      if (cmd === 'verify_seal_text') return { ok: true, messages: 6, sealed_at: '2026-12-18T14:38:04Z', device: 'this device', same_device: true };
      throw new Error('unexpected ' + cmd);
    });
    await seal();
    fireEvent.click(screen.getByRole('button', { name: 'Check a sealed copy' }));
    const found = await screen.findByTestId('checked-result');
    expect(before(screen.getByRole('button', { name: 'Check a sealed copy' }), found)).toBe(true);
    expect(found.textContent.length).toBeGreaterThan(10);
    await waitFor(() => expect(shown).toHaveBeenCalledWith('checked-result'));
    // The check says its piece in its own line: the sealed file and its sentence are still there.
    expect(screen.getByText('✓ Sealed. Save it on this phone, or send it.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Save on this phone' })).toBeInTheDocument();
  } finally {
    Element.prototype.scrollIntoView = had;
    delete window.__pickFilesResolve; delete window.__pickFilesReject;
  }
});
