// The whole page with the backend and the phone stood in for: while Zynkbot is speaking,
// one Stop is above the message box, and it is there even when the page is opened after
// the phone began to speak (KI-187).
import React from 'react';
import { render, screen, act, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import App from './App';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a), convertFileSrc: (p) => p }));
jest.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}), emit: () => Promise.resolve() }));
jest.mock('@tauri-apps/plugin-dialog', () => ({ open: () => Promise.resolve(null), save: () => Promise.resolve(null), confirm: () => Promise.resolve(true), ask: () => Promise.resolve(true), message: () => Promise.resolve() }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: () => Promise.resolve() }));
jest.mock('react-force-graph-2d', () => () => null);

const thread = { session_id: 't1', last_active: new Date().toISOString(), message_count: 2, title: 'Oil for the car' };
const rows = [
  { id: 1, role: 'user', content: 'what oil does the car take', created_at: '2026-12-09T12:00:00+00:00' },
  { id: 2, role: 'assistant', content: 'It takes 0W-20.', created_at: '2026-12-09T12:00:05+00:00' },
];

// The phone's side: whether its own voice is speaking, and what the page asked of it.
let phone;
beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  phone = { speaking: false, stops: 0 };
  window.WakeWordBridge = {
    isNativeSpeaking: () => phone.speaking,
    stopSpeaking: () => { phone.stops += 1; },
    isModelReady: () => false,
    start: () => {}, stop: () => {}, log: () => {},
    drainNativeTurns: () => '[]',
    startOnBoot: () => false, setStartOnBoot: () => {},
    enrollmentStatus: () => '{}', wakeState: () => 'off',
  };
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'get_latest_thread': return thread;
      case 'get_conversation_messages': return args.sessionId === 't1' ? rows : [];
      case 'is_thread_closed': return false;
      case 'list_conversation_sessions': { const now = new Date().toISOString(); return [{ ...thread, started_at: now, last_active: now, pinned: false }]; }
      default: return undefined;
    }
  });
});
afterEach(() => { delete window.WakeWordBridge; delete window.__nativeSpeaking; jest.useRealTimers(); jest.restoreAllMocks(); });

const pass = async (ms = 0) => {
  await act(async () => {
    if (ms) jest.advanceTimersByTime(ms);
    for (let i = 0; i < 30; i++) await Promise.resolve();
  });
};
const start = async () => { render(<App />); await pass(); await pass(3000); await pass(1100); };
const bar = () => screen.queryByRole('button', { name: 'Stop speaking' });
const phoneSays = async (on) => { phone.speaking = on; await act(async () => { window.__nativeSpeaking(on); }); await pass(); };

test('nothing is speaking: no Stop bar', async () => {
  await start();
  expect(screen.getByText('It takes 0W-20.')).toBeInTheDocument();
  expect(bar()).toBeNull();
});

test('the app opened while the phone is already speaking shows the Stop, though no push ever came', async () => {
  phone.speaking = true;
  await start();
  expect(bar()).toBeInTheDocument();
});

test('the Stop appears when the phone begins to speak and goes when it says it has finished', async () => {
  await start();
  await phoneSays(true);
  expect(bar()).toBeInTheDocument();
  // The reply before this one is not marked as the one being read.
  expect(screen.queryByLabelText('Stop reading')).toBeNull();
  await phoneSays(false);
  expect(bar()).toBeNull();
});

test('pressing the Stop tells the phone to stop', async () => {
  await start();
  await phoneSays(true);
  fireEvent.click(bar());
  expect(phone.stops).toBe(1);
  expect(bar()).toBeNull();          // gone at the press
});

test('a "finished" that never arrives does not leave the Stop on screen: the page asks the phone', async () => {
  await start();
  await phoneSays(true);
  phone.speaking = false;            // the phone has finished, and its push to the page was lost
  expect(bar()).toBeInTheDocument();
  await pass(1100);
  expect(bar()).toBeNull();
});

test('with the thread empty the Stop is in the same place', async () => {
  mockInvoke.mockImplementation(async (cmd) => {
    switch (cmd) {
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'get_latest_thread': return null;
      case 'list_conversation_sessions': return [];
      default: return undefined;
    }
  });
  phone.speaking = true;
  await start();
  expect(bar()).toBeInTheDocument();
  expect(screen.queryByText(/Reading aloud/)).toBeNull();
});
