// The whole page with the backend stood in for: the one-time note about the model on the
// device ("You are now using the local model…") waits while a tour plays, and comes when
// the tour is closed. On a new phone "Show me around first", on the last screen of setup,
// started the tour and the note at the same moment: the tour moves on by itself, so it
// ran on behind the box while the person read it (Matt, 2027-01-01: "the box waits until
// the tour is closed and then appears then. That's fine.").
import React from 'react';
import { render, screen, act, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import App from './App';

const mockInvoke = jest.fn();
const mockMessage = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a), convertFileSrc: (p) => p }));
jest.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}), emit: () => Promise.resolve() }));
jest.mock('@tauri-apps/plugin-dialog', () => ({ open: () => Promise.resolve(null), save: () => Promise.resolve(null), confirm: () => Promise.resolve(true), ask: () => Promise.resolve(true), message: (...a) => mockMessage(...a) }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: () => Promise.resolve() }));
jest.mock('react-force-graph-2d', () => () => null);

const SEEN = 'zynkbot_local_model_intro_seen';
const OWN_MODEL = { id: '/models/own-model.gguf', name: 'Own model', type: 'local' };

beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  mockMessage.mockReset();
  mockMessage.mockImplementation(() => Promise.resolve());
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd) => {
    switch (cmd) {
      case 'app_version': return '1.0.0-beta1 (build abc1234)';
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'is_thread_closed': return false;
      case 'list_conversation_sessions': return [];
      case 'get_conversation_messages': return [];
      case 'get_models': return [OWN_MODEL];
      default: return undefined;
    }
  });
});
afterEach(() => { jest.useRealTimers(); jest.restoreAllMocks(); });

const pass = async (ms = 0) => {
  await act(async () => {
    if (ms) jest.advanceTimersByTime(ms);
    for (let i = 0; i < 30; i++) await Promise.resolve();
  });
};
const settle = async () => { await pass(); await pass(3000); await pass(1100); };
const noteCalls = () => mockMessage.mock.calls.filter(([text]) => /^You are now using the local model\./.test(String(text)));

test('with no tour playing, the note about the model on the device comes at once, and only once', async () => {
  render(<App />);
  await settle();
  expect(noteCalls().length).toBe(1);
  expect(localStorage.getItem(SEEN)).toBe('1');
  // A tour played afterwards does not bring the note back.
  act(() => { window.dispatchEvent(new CustomEvent('zynk-tour', { detail: 'start' })); });
  await pass();
  fireEvent.click(screen.getByLabelText('Close the tour'));
  await pass();
  expect(noteCalls().length).toBe(1);
});

test('while a tour plays the note waits, and it comes when the tour is closed', async () => {
  render(<App />);
  // The tour is asked for before the list of models has come back, as at the end of setup.
  act(() => { window.dispatchEvent(new CustomEvent('zynk-tour', { detail: 'start' })); });
  await settle();
  expect(screen.getByRole('dialog', { name: 'Tour: The basics' })).toBeInTheDocument();
  expect(localStorage.getItem('zynkbot_preferred_model')).toBe(OWN_MODEL.id);
  // The model on the device is chosen, the tour is up: no box over it, and nothing marked as shown.
  expect(noteCalls().length).toBe(0);
  expect(localStorage.getItem(SEEN)).toBeNull();
  // The tour moves on by itself for a long while: still no box.
  await pass(60000);
  expect(noteCalls().length).toBe(0);
  fireEvent.click(screen.getByLabelText('Close the tour'));
  await pass();
  expect(screen.queryByRole('dialog', { name: 'Tour: The basics' })).toBeNull();
  expect(noteCalls().length).toBe(1);
  expect(localStorage.getItem(SEEN)).toBe('1');
});

test('a tour started from the last card of another keeps the note waiting', async () => {
  render(<App />);
  act(() => { window.dispatchEvent(new CustomEvent('zynk-tour', { detail: 'start' })); });
  await settle();
  act(() => { window.dispatchEvent(new CustomEvent('zynk-tour', { detail: 'voice' })); });
  await pass();
  expect(screen.getByRole('dialog', { name: 'Tour: Using Hey Zynk and voice' })).toBeInTheDocument();
  expect(noteCalls().length).toBe(0);
  fireEvent.click(screen.getByLabelText('Close the tour'));
  await pass();
  expect(noteCalls().length).toBe(1);
});
