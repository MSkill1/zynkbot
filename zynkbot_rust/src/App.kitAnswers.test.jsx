/* eslint-disable testing-library/no-node-access */
// The whole page with the backend stood in for: "Change your answers" in the Kits & snap-ins
// list beside the message box opens the kit's own page in System Controls with its questions
// open (KI-235, 2026-12-19). Nothing where the kits are used led to where an answer such as
// a way of eating is kept.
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
  kit({ id: 'grocery', name: 'Grocery', prompts: [{ label: 'My list', action: 'open_list' }] }),
  kit({ id: 'kitchen', name: 'Kitchen', paid: true, access: 'beta', prompts: [{ label: 'My kitchen', action: 'open_kitchen' }],
    questions: [{ id: 'diet', text: 'Are you following a way of eating right now?' }], answers: { diet: 'keto' } }),
  kit({ id: 'diet', name: 'Diet', kind: 'snapin', paid: true, access: 'beta', prompts: [{ label: 'Food log', action: 'open_diet' }],
    questions: [{ id: 'kcal', text: 'Calories a day?', label: 'Calories' }], answers: { kcal: '2500' } }),
];
const width = window.innerWidth;

beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd) => {
    switch (cmd) {
      case 'app_version': return '0.9.7-beta3 (build abc1234)';
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'is_thread_closed': return false;
      case 'list_conversation_sessions': return [];
      case 'get_conversation_messages': return [];
      case 'list_kits': return { kits: KITS, future: [] };
      default: return undefined;
    }
  });
});
afterEach(() => { window.innerWidth = width; jest.useRealTimers(); jest.restoreAllMocks(); });

const pass = async (ms = 0) => {
  await act(async () => {
    if (ms) jest.advanceTimersByTime(ms);
    for (let i = 0; i < 30; i++) await Promise.resolve();
  });
};
const start = async () => { render(<App />); await pass(); await pass(3000); await pass(1100); };
const answersOf = async (name) => {
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  fireEvent.click(screen.getByText('Change your answers'));
  fireEvent.click(screen.getByLabelText(`${name}: change your answers`));
  await pass();
};

test('on a phone, Change your answers opens the Kitchen kit\'s questions on the Kits page, and Diet\'s on the Snap-ins page', async () => {
  window.innerWidth = 400;
  await start();
  // Nothing of the Kits page until it is asked for.
  expect(screen.queryByDisplayValue('keto')).toBeNull();
  await answersOf('Kitchen');
  expect(screen.getByRole('dialog', { name: 'Kits' })).toBeInTheDocument();
  expect(screen.getByText('Are you following a way of eating right now?')).toBeInTheDocument();
  expect(screen.getByDisplayValue('keto')).toBeInTheDocument();
  // Opened from the conversation, the page's X is a plain Close and leads back there.
  fireEvent.click(screen.getByLabelText('Close'));
  await pass();
  expect(screen.queryByDisplayValue('keto')).toBeNull();

  await answersOf('Diet');
  expect(screen.getByRole('dialog', { name: 'Snap-ins' })).toBeInTheDocument();
  expect(screen.getByText('Calories a day?')).toBeInTheDocument();
  expect(screen.getByDisplayValue('2500')).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Close'));
  await pass();

  // The Kits page opened the ordinary way afterwards has no questions open.
  fireEvent.click(screen.getByTitle('Open System Controls'));
  await pass();
  fireEvent.click(screen.getByText('Kits').closest('button'));
  await pass();
  expect(screen.getByText('Your answers')).toBeInTheDocument();
  expect(screen.queryByDisplayValue('keto')).toBeNull();
});

test('on a computer the same button is in the list beside the message box', async () => {
  window.innerWidth = 1280;
  await start();
  await answersOf('Kitchen');
  expect(screen.getByDisplayValue('keto')).toBeInTheDocument();
});
