// The whole page with the backend stood in for: New pressed on another device clears an
// idle device that is showing the same thread (KI-137). The rule itself is tested in
// utils/closedElsewhere.test.js; this is the wiring in App.jsx.
import React from 'react';
import { render, screen, act, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import App from './App';

const mockInvoke = jest.fn();
const mockHandlers = {};
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a), convertFileSrc: (p) => p }));
jest.mock('@tauri-apps/api/event', () => ({
  listen: (name, cb) => { (mockHandlers[name] = mockHandlers[name] || []).push(cb); return Promise.resolve(() => {}); },
  emit: () => Promise.resolve(),
}));
// Every question the page asks is answered Yes.
jest.mock('@tauri-apps/plugin-dialog', () => ({ open: () => Promise.resolve(null), save: () => Promise.resolve(null), confirm: () => Promise.resolve(true), ask: () => Promise.resolve(true), message: () => Promise.resolve() }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: () => Promise.resolve() }));
jest.mock('react-force-graph-2d', () => () => null);

const NOTICE = 'This conversation was closed on another device. It is in History.';
const thread = { session_id: 't1', last_active: new Date().toISOString(), message_count: 2, title: 'Oil for the car' };
const rows = [
  { id: 1, role: 'user', content: 'what oil does the car take', created_at: '2026-12-09T12:00:00+00:00' },
  { id: 2, role: 'assistant', content: 'It takes 0W-20.', created_at: '2026-12-09T12:00:05+00:00' },
];

// What the backend says; each test moves these.
let backend;
beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  for (const k of Object.keys(mockHandlers)) delete mockHandlers[k];
  backend = { latest: { ...thread }, closed: {}, asked: [], reply: null };
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'get_latest_thread': return backend.latest;
      case 'get_conversation_messages': return args.sessionId === 't1' ? rows : [];
      case 'is_thread_closed': backend.asked.push(args.sessionId); return backend.closed[args.sessionId] === true;
      case 'list_conversation_sessions': { const now = new Date().toISOString(); return [{ ...thread, started_at: now, last_active: now, pinned: false }]; }
      case 'send_message_with_memory': return { reply_text: backend.reply, recalled_memories: [] };
      default: return undefined;
    }
  });
});
afterEach(() => { jest.useRealTimers(); jest.restoreAllMocks(); });

// Let time pass and every promise settle.
const pass = async (ms = 0) => {
  await act(async () => {
    if (ms) jest.advanceTimersByTime(ms);
    for (let i = 0; i < 30; i++) await Promise.resolve();
  });
};
const syncNews = async (payload = { deleted: [], touched: ['t1'] }) => {
  await act(async () => { for (const cb of mockHandlers['zynksync-threads-changed'] || []) cb({ payload }); });
  await pass();
};

// The page up, past its start-up look (2.5 s after the user is known) and past the one
// look at a thread that follows its being put on screen (1 s later).
const start = async () => { render(<App />); await pass(); await pass(3000); await pass(1100); backend.asked = []; };
const shown = () => screen.queryByText('It takes 0W-20.') !== null;
const said = () => screen.queryByText(NOTICE) !== null;
const backToThisDevice = async () => { fireEvent.focus(window); await pass(); };
const type = (text) => fireEvent.change(screen.getByPlaceholderText(/Type your message/), { target: { value: text } });

test('New on another device clears an idle device that is showing the thread, and one line says why', async () => {
  await start();
  expect(shown()).toBe(true);
  expect(said()).toBe(false);

  backend.closed.t1 = true; backend.latest = null;   // New was pressed on the other device, and the mark has synced
  await syncNews();

  expect(shown()).toBe(false);
  expect(said()).toBe(true);
  expect(sessionStorage.getItem('zynkbot_session_id')).not.toBe('t1');
  await pass(8100);
  expect(said()).toBe(false);                         // the line goes away by itself

  // The empty conversation that took its place is not asked about again.
  backend.asked = [];
  await syncNews(); await backToThisDevice();
  expect(backend.asked).toEqual([]);
});

test('a device that only comes back to the front later clears then', async () => {
  await start();
  backend.closed.t1 = true; backend.latest = null;
  await backToThisDevice();
  expect(shown()).toBe(false);
  expect(said()).toBe(true);
});

test('a draft in the box keeps the thread; with the box empty again the device clears at its next look', async () => {
  await start();
  type('and which filter');
  backend.closed.t1 = true; backend.latest = null;
  await syncNews(); await backToThisDevice();
  expect(shown()).toBe(true);
  expect(said()).toBe(false);

  type('');
  await pass(46000);                                  // the look that follows a sync once the device has been quiet
  expect(shown()).toBe(false);
  expect(said()).toBe(true);
});

test('while the microphone is taking dictation the thread is kept; after it the device clears at its next look', async () => {
  await start();
  await act(async () => { window.dispatchEvent(new CustomEvent('zynkbot:dictation', { detail: { active: true } })); });
  backend.closed.t1 = true; backend.latest = null;
  await syncNews(); await backToThisDevice();
  expect(shown()).toBe(true);
  expect(said()).toBe(false);

  await act(async () => { window.dispatchEvent(new CustomEvent('zynkbot:dictation', { detail: { active: false } })); });
  await backToThisDevice();
  expect(shown()).toBe(false);
  expect(said()).toBe(true);
});

test('a closed thread opened from History to read stays on screen', async () => {
  backend.closed.t1 = true; backend.latest = null;    // closed with New some time ago
  await start();
  expect(shown()).toBe(false);

  fireEvent.click(screen.getByTitle('Browse past conversations'));
  await pass();
  fireEvent.click(screen.getByText('Oil for the car'));
  await pass();
  fireEvent.click(screen.getByText('Resume'));
  await pass();
  expect(shown()).toBe(true);

  await pass(1100);                                   // it is asked about once it is on screen
  expect(backend.asked).toContain('t1');
  await syncNews(); await backToThisDevice();
  expect(shown()).toBe(true);
  expect(said()).toBe(false);
});

test('closed elsewhere while a draft was in the box, then opened again by hand from History: it stays', async () => {
  await start();
  type('and which filter');
  backend.closed.t1 = true; backend.latest = null;
  await syncNews();
  expect(shown()).toBe(true);
  type('');

  fireEvent.click(screen.getByTitle('Browse past conversations'));
  await pass();
  fireEvent.click(screen.getAllByText('Oil for the car').pop());
  await pass();
  fireEvent.click(screen.getByText('Resume'));
  await pass(1100);
  await pass(46000);                                  // and past the look that follows the sync
  expect(shown()).toBe(true);
  expect(said()).toBe(false);
});

test('an open thread opened from History is cleared when New is pressed on it elsewhere afterwards', async () => {
  backend.latest = null;                              // not the latest thread, so it does not come up by itself
  await start();
  fireEvent.click(screen.getByTitle('Browse past conversations'));
  await pass();
  fireEvent.click(screen.getByText('Oil for the car'));
  await pass();
  fireEvent.click(screen.getByText('Resume'));
  await pass(1100);
  expect(shown()).toBe(true);

  backend.closed.t1 = true;
  await syncNews();
  expect(shown()).toBe(false);
  expect(said()).toBe(true);
});

test('the device that pressed New is as before: the thread is closed, the screen is empty, nothing more is said or asked', async () => {
  await start();
  fireEvent.click(screen.getByTitle('Start a new conversation'));
  await pass();
  expect(mockInvoke).toHaveBeenCalledWith('close_thread', { sessionId: 't1', userId: 'u1' });
  expect(shown()).toBe(false);

  backend.closed.t1 = true; backend.latest = null; backend.asked = [];
  await syncNews(); await backToThisDevice(); await pass(46000);
  expect(said()).toBe(false);
  expect(backend.asked).toEqual([]);
});

test('a thread this device has just written in is kept when a close only looks newer; a New pressed after its reply clears it', async () => {
  await start();
  backend.reply = 'The filter is a 15208.';
  type('and which filter');
  fireEvent.click(screen.getByTitle('Send message'));
  await pass();
  expect(screen.getByText('The filter is a 15208.')).toBeInTheDocument();

  // Another device's clock runs ahead: its earlier New reads as newer than this message.
  backend.closed.t1 = true; backend.latest = null; backend.asked = [];
  await pass(3100);                                   // the look that follows this device's own reply
  expect(backend.asked).toEqual(['t1']);
  await syncNews(); await backToThisDevice();
  expect(shown()).toBe(true);
  expect(said()).toBe(false);

  // Seen open again after its own message, then New on another device: cleared.
  backend.closed.t1 = false; backend.latest = { ...thread };
  await backToThisDevice();
  backend.closed.t1 = true; backend.latest = null;
  await syncNews();
  expect(shown()).toBe(false);
  expect(said()).toBe(true);
});

test('when the conversation went on in a new thread elsewhere, this device clears first and opens that thread at its next look', async () => {
  await start();
  const newer = [
    { id: 11, role: 'user', content: 'what is for dinner', created_at: '2026-12-09T13:00:00+00:00' },
    { id: 12, role: 'assistant', content: 'There is soup.', created_at: '2026-12-09T13:00:05+00:00' }];
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'get_latest_thread': return { session_id: 't2', last_active: new Date().toISOString(), message_count: 2, title: 'Dinner' };
      case 'get_conversation_messages': return args.sessionId === 't2' ? newer : rows;
      case 'is_thread_closed': return args.sessionId === 't1';
      default: return undefined;
    }
  });
  await syncNews();                                   // a device touched in the last 45 s is not moved to another thread
  expect(shown()).toBe(false);
  expect(said()).toBe(true);
  expect(screen.queryByText('There is soup.')).toBeNull();

  await backToThisDevice();                           // as for any empty conversation
  expect(screen.getByText('There is soup.')).toBeInTheDocument();
});

// What was already there and now runs beside the new look, or through the same clearing.
test('a thread continued on another device is still refreshed in place', async () => {
  await start();
  const more = [...rows,
    { id: 3, role: 'user', content: 'and which filter', created_at: '2026-12-09T12:01:00+00:00' },
    { id: 4, role: 'assistant', content: 'The filter is a 15208.', created_at: '2026-12-09T12:01:05+00:00' }];
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'get_latest_thread': return { ...thread, message_count: 4, last_active: new Date(Date.now() + 60000).toISOString() };
      case 'get_conversation_messages': return args.sessionId === 't1' ? more : [];
      case 'is_thread_closed': return false;
      default: return undefined;
    }
  });
  await syncNews();
  expect(screen.getByText('The filter is a 15208.')).toBeInTheDocument();
  expect(shown()).toBe(true);
  expect(said()).toBe(false);
});

test('a thread deleted on another device still closes here, with its own line', async () => {
  await start();
  await syncNews({ deleted: ['t1'], touched: [] });
  expect(shown()).toBe(false);
  expect(screen.getByText('This conversation was deleted on another device, so it was closed here.')).toBeInTheDocument();
  expect(said()).toBe(false);
  expect(sessionStorage.getItem('zynkbot_session_id')).not.toBe('t1');
});
