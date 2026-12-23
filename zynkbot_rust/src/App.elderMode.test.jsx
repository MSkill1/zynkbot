/* eslint-disable testing-library/no-node-access */
// The whole page with the backend stood in for, in Elder mode (branch `elder`). Checked here
// is what the simple first screen takes from the usual app: the Stop button of a ringing
// reminder, and the line of a reminder that has rung. Until 2026-12-23 the two stood in the
// usual app only, and on a computer a ring could not be stopped from the simple screen.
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

let ring;
beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  // What a phone's own clock reports while a to-do reminder rings.
  ring = { ringing: true, reminder: { name: 'Take the evening pills', at: Date.now() }, timers: [], alarms: [], sw_running: false, sw_elapsed_ms: 0 };
  window.VoiceCommandBridge = { timerState: () => JSON.stringify(ring), stopRinging: jest.fn(() => { ring = { ...ring, ringing: false }; }) };
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd) => {
    switch (cmd) {
      case 'app_version': return '0.9.7-beta3 (build abc1234)';
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'get_containment_mode': return 'elder';
      case 'get_api_keys': return { OPENAI_API_KEY: 'a-key' };
      case 'list_kits': return { kits: [], future: [] };
      default: return undefined;
    }
  });
});
afterEach(() => { delete window.VoiceCommandBridge; jest.useRealTimers(); jest.restoreAllMocks(); });

const pass = async (ms = 0) => {
  await act(async () => {
    if (ms) jest.advanceTimersByTime(ms);
    for (let i = 0; i < 30; i++) await Promise.resolve();
  });
};
const start = async () => { render(<App />); await pass(); await pass(3000); await pass(1100); };

test('a ringing reminder is stopped from the simple screen, and its line stays in sight', async () => {
  await start();
  expect(screen.getByRole('button', { name: 'Talk to Zynkbot' })).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /Reminder: Take the evening pills · Stop/ }));
  await pass();
  expect(window.VoiceCommandBridge.stopRinging).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole('button', { name: /· Stop/ })).toBeNull();
  // Rung and stopped, the reminder's line stays, with Dismiss, on the first screen and in the conversation.
  expect(screen.getByText(/Reminder: Take the evening pills/)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Dismiss' })).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Talk to Zynkbot' }));
  expect(screen.getByText(/Reminder: Take the evening pills/)).toBeInTheDocument();
});
