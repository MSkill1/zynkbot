/* eslint-disable testing-library/no-node-access */
// The whole page with the backend stood in for, in HIPAA mode (Matt, 2026-12-21: "when in
// HIPAA mode ... disable all kits and snap-ins"; "Disable voice through OpenAI in HIPAA
// mode. Use the local model."). The Kits & snap-ins button and the two lines in System
// Controls are grayed and say why; nothing a kit adds is offered; a reply is not sent to
// OpenAI to be read aloud; and the phone is told to dictate on the device.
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

const kit = (o) => ({ icon: '', tagline: '', questions: [], intro: [], how: [], prompts: [], enabled: true, unlocked: true, paid: false, kind: '', access: 'free', trial_days_left: 0, answers: {}, ...o });
const KITS = [
  kit({ id: 'todo', name: 'To-do', prompts: [{ label: 'My list', action: 'open_todo' }] }),
  kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', prompts: [{ label: 'My kitchen', action: 'open_kitchen' }] }),
  kit({ id: 'diet', name: 'Diet', kind: 'snapin', paid: true, access: 'beta', prompts: [{ label: 'Food log', action: 'open_diet' }] }),
];
const thread = { session_id: 't1', last_active: new Date().toISOString(), message_count: 2, title: 'Oil for the car' };
const rows = [
  { id: 1, role: 'user', content: 'what oil does the car take', created_at: '2026-12-09T12:00:00+00:00' },
  { id: 2, role: 'assistant', content: 'It takes 0W-20.', created_at: '2026-12-09T12:00:05+00:00' },
];
const OFF = 'Kits and snap-ins are off in HIPAA mode';
const width = window.innerWidth;
let mode;
let sentToOpenAi;

beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  mode = 'hipaa';
  sentToOpenAi = [];
  global.fetch = jest.fn(async (url) => { sentToOpenAi.push(String(url)); return { ok: false }; });
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'app_version': return '0.9.7-beta3 (build abc1234)';
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'get_containment_mode': return mode;
      case 'get_api_keys': return { OPENAI_API_KEY: 'a-key' };
      case 'get_latest_thread': return thread;
      case 'get_conversation_messages': return args.sessionId === 't1' ? rows : [];
      case 'is_thread_closed': return false;
      case 'list_conversation_sessions': { const now = new Date().toISOString(); return [{ ...thread, started_at: now, last_active: now, pinned: false }]; }
      case 'list_kits': return { kits: KITS, future: [] };
      default: return undefined;
    }
  });
});
afterEach(() => { window.innerWidth = width; delete window.AndroidPaths; delete global.fetch; jest.useRealTimers(); jest.restoreAllMocks(); });

const pass = async (ms = 0) => {
  await act(async () => {
    if (ms) jest.advanceTimersByTime(ms);
    for (let i = 0; i < 30; i++) await Promise.resolve();
  });
};
const start = async () => { render(<App />); await pass(); await pass(3000); await pass(1100); };

test('in HIPAA mode the Kits & snap-ins button is grayed, opens nothing and says why', async () => {
  window.innerWidth = 1280;
  await start();
  expect(screen.queryByLabelText('Your kits and snap-ins')).toBeNull();
  const button = screen.getByLabelText(OFF);
  expect(button).toHaveTextContent('Kits & snap-ins');
  expect(button).toHaveAttribute('aria-disabled', 'true');
  expect(screen.queryByText(`${OFF}.`)).toBeNull();
  fireEvent.click(button);
  await pass();
  expect(screen.getByText(`${OFF}.`)).toBeInTheDocument();
  // No sheet of kits rose above the message box.
  expect(screen.queryByRole('group', { name: 'Your kits and snap-ins' })).toBeNull();
  expect(screen.queryByText('Change your answers')).toBeNull();
});

test('on a phone the same button is grayed too', async () => {
  window.innerWidth = 400;
  await start();
  const button = screen.getByLabelText(OFF);
  expect(button).toHaveTextContent(/Kits &\s*snap-ins/);
  fireEvent.click(button);
  await pass();
  expect(screen.getByText(`${OFF}.`)).toBeInTheDocument();
  expect(screen.queryByText('Kitchen')).toBeNull();
});

test('the Kits and Snap-ins lines in System Controls say they are off and open no page', async () => {
  window.innerWidth = 1280;
  await start();
  fireEvent.click(screen.getByTitle('Open System Controls'));
  await pass();
  expect(screen.getAllByText('Off in HIPAA mode')).toHaveLength(2);
  fireEvent.click(screen.getByText('Kits').closest('button'));
  await pass();
  expect(screen.queryByRole('dialog', { name: 'Kits' })).toBeNull();
  expect(screen.getByText(`${OFF}.`)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Snap-ins').closest('button'));
  await pass();
  expect(screen.queryByRole('dialog', { name: 'Snap-ins' })).toBeNull();
});

test('in another mode the same button opens the kits, and the lines say which are on', async () => {
  mode = 'sovereign';
  window.innerWidth = 1280;
  await start();
  expect(screen.queryByLabelText(OFF)).toBeNull();
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  expect(screen.getByRole('group', { name: 'Your kits and snap-ins' })).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Hide your kits and snap-ins'));
  fireEvent.click(screen.getByTitle('Open System Controls'));
  await pass();
  expect(screen.queryByText('Off in HIPAA mode')).toBeNull();
  expect(screen.getByText('On: To-do, Kitchen')).toBeInTheDocument();
  expect(screen.getByText('On: Diet')).toBeInTheDocument();
});

test('in HIPAA mode Read aloud sends nothing to OpenAI and says why', async () => {
  window.innerWidth = 1280;
  await start();
  fireEvent.click(screen.getByLabelText('Read this reply aloud'));
  await pass();
  expect(sentToOpenAi).toEqual([]);
  expect(screen.getByText('Read aloud uses OpenAI, so it is off in HIPAA mode.')).toBeInTheDocument();
});

test('in another mode Read aloud does go to OpenAI', async () => {
  mode = 'sovereign';
  window.innerWidth = 1280;
  await start();
  fireEvent.click(screen.getByLabelText('Read this reply aloud'));
  await pass();
  expect(sentToOpenAi).toHaveLength(1);
  expect(sentToOpenAi[0]).toMatch(/^https:\/\/api\.openai\.com\//);
});

test('a phone with OpenAI dictation chosen is told to dictate on the device while the mode is HIPAA', async () => {
  const told = [];
  window.AndroidPaths = { setVoiceInputSource: (v) => told.push(v) };
  localStorage.setItem('zynkbot_voice_input_source', 'openai');
  window.innerWidth = 400;
  await start();
  expect(told.length).toBeGreaterThan(0);
  expect(told[told.length - 1]).toBe('vosk');
  // The choice itself is kept for when the mode is left.
  expect(localStorage.getItem('zynkbot_voice_input_source')).toBe('openai');
});

// Matt, 2026-12-21: the Memory Manager stays open in HIPAA mode. On a computer the button
// beside "Recent Memories" was still grayed in that mode, while the Memory Manager line in
// System Controls opened the same window.
test('in HIPAA mode the Memory Manager button beside Recent Memories is not grayed', async () => {
  window.innerWidth = 1280;
  await start();
  expect(screen.queryByTitle('Memory storage is disabled in HIPAA mode')).toBeNull();
  expect(screen.getByTitle('Open Memory Manager')).toBeEnabled();
});

