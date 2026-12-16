import React from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
import ZChatModal, { sameMessages } from './ZChatModal';
import { invoke } from '@tauri-apps/api/core';
import { attachSelectionPin } from '../utils/selectionPin';

jest.mock('@tauri-apps/api/core', () => ({ invoke: jest.fn() }));
jest.mock('./VoiceButton', () => ({ __esModule: true, default: () => null }));
jest.mock('../utils/selectionPin', () => ({ attachSelectionPin: jest.fn() }));

const device = { device_id: 'dev-b', device_name: 'Tablet' };
const two = () => ([
  { from_device_id: 'dev-a', message_text: 'Bring the blue folder', sent_at: '2031-03-05T09:00:00Z' },
  { from_device_id: 'dev-b', message_text: 'It is on the shelf', sent_at: '2031-03-05T09:01:00Z' },
]);

let scrolls;
beforeEach(() => {
  jest.clearAllMocks();
  attachSelectionPin.mockImplementation(() => () => {});   // what it gives back is called when the window closes
  scrolls = jest.fn();
  window.HTMLElement.prototype.scrollIntoView = scrolls;
  Object.assign(navigator, { clipboard: { writeText: jest.fn().mockResolvedValue() } });
  invoke.mockImplementation((cmd) => {
    if (cmd === 'zchat_get_messages') return Promise.resolve({ messages: two() });
    return Promise.resolve({ success: true });
  });
});

const open = async () => {
  render(<ZChatModal isOpen onClose={() => {}} apiBaseUrl="" device={device} currentDeviceId="dev-a" />);
  await screen.findByText('Bring the blue folder');
};

test('each message has its own Copy, and it copies that message alone', async () => {
  await open();
  const buttons = screen.getAllByRole('button', { name: 'Copy message' });
  expect(buttons).toHaveLength(2);
  fireEvent.click(buttons[1]);
  expect(navigator.clipboard.writeText).toHaveBeenCalledWith('It is on the shelf');
  // The pressed one says so; the other is as it was.
  expect(await screen.findAllByRole('button', { name: 'Copied' })).toHaveLength(1);
  expect(screen.getAllByRole('button', { name: 'Copy message' })).toHaveLength(1);
});

test('the list of messages gets the guard that keeps a long selection whole', async () => {
  await open();
  expect(attachSelectionPin).toHaveBeenCalledTimes(1);
  const list = attachSelectionPin.mock.calls[0][0];
  expect(list).toBeInstanceOf(HTMLElement);
  expect(list.textContent).toContain('Bring the blue folder');
});

test('the same list coming back from the poll moves nothing', async () => {
  jest.useFakeTimers();
  try {
    render(<ZChatModal isOpen onClose={() => {}} apiBaseUrl="" device={device} currentDeviceId="dev-a" />);
    await act(async () => { await Promise.resolve(); await Promise.resolve(); });
    expect(screen.getByText('Bring the blue folder')).toBeTruthy();
    const after = scrolls.mock.calls.length;
    await act(async () => { jest.advanceTimersByTime(3100); await Promise.resolve(); await Promise.resolve(); });
    await act(async () => { jest.advanceTimersByTime(3100); await Promise.resolve(); await Promise.resolve(); });
    expect(invoke.mock.calls.filter(c => c[0] === 'zchat_get_messages').length).toBeGreaterThanOrEqual(3);
    expect(scrolls.mock.calls.length).toBe(after);
  } finally {
    jest.useRealTimers();
  }
});

test('a new message does bring the list to its end', async () => {
  jest.useFakeTimers();
  try {
    render(<ZChatModal isOpen onClose={() => {}} apiBaseUrl="" device={device} currentDeviceId="dev-a" />);
    await act(async () => { await Promise.resolve(); await Promise.resolve(); });
    const after = scrolls.mock.calls.length;
    invoke.mockImplementation((cmd) => {
      if (cmd === 'zchat_get_messages') return Promise.resolve({ messages: [...two(), { from_device_id: 'dev-b', message_text: 'Found it', sent_at: '2031-03-05T09:02:00Z' }] });
      return Promise.resolve({ success: true });
    });
    await act(async () => { jest.advanceTimersByTime(3100); await Promise.resolve(); await Promise.resolve(); });
    expect(screen.getByText('Found it')).toBeTruthy();
    expect(scrolls.mock.calls.length).toBeGreaterThan(after);
  } finally {
    jest.useRealTimers();
  }
});

test('two lists are the same only when every message is', () => {
  expect(sameMessages(two(), two())).toBe(true);
  expect(sameMessages(two(), two().slice(0, 1))).toBe(false);
  const changed = two(); changed[1].message_text = 'It is in the drawer';
  expect(sameMessages(two(), changed)).toBe(false);
});
