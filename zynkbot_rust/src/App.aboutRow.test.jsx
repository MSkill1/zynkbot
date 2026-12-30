/* eslint-disable testing-library/no-node-access */
// The whole page with the backend stood in for: on a phone, System Controls has an About
// row that says the version, and the About page says where to write for help (KI-230,
// 2026-12-19). A computer keeps About at the top of the window and gets no such row.
// Since 2026-12-29 the About row and the help row are behind the Advanced line, and
// ZynkLink has a row of its own outside it (Matt: "Put the About inside the Advanced tab").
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

const VERSION = '0.9.7-beta3 (build abc1234)';
const width = window.innerWidth;

beforeEach(() => {
  jest.useFakeTimers();
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  sessionStorage.clear(); localStorage.clear();
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd) => {
    switch (cmd) {
      case 'app_version': return VERSION;
      case 'check_needs_setup': return false;
      case 'get_user_identity': return { user_id: 'u1' };
      case 'is_thread_closed': return false;
      case 'list_conversation_sessions': return [];
      case 'get_conversation_messages': return [];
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

test('on a phone, System Controls has an About row with the version, and About says where to write for help', async () => {
  window.innerWidth = 400;
  await start();
  fireEvent.click(screen.getByTitle('Open System Controls'));
  await pass();
  // Before Advanced is tapped: ZynkLink is in the list, About and the help row are not,
  // and the Advanced line names them.
  expect(screen.getByText("Other people's Zynkbots: files and chat")).toBeInTheDocument();
  expect(screen.queryByText(`Zynkbot version ${VERSION}`)).toBeNull();
  expect(screen.queryByText('Help and documentation')).toBeNull();
  const advanced = screen.getByText('Advanced').closest('button');
  expect(advanced).toHaveTextContent(/Help, About, Ensemble, Experimental/);
  expect(advanced).not.toHaveTextContent('ZynkLink');
  fireEvent.click(advanced);
  await pass();
  expect(screen.getByText('Help and documentation')).toBeInTheDocument();
  const row = screen.getByText(`Zynkbot version ${VERSION}`).closest('button');
  expect(row).toHaveTextContent('About');
  // Nothing of the About page before the row is tapped.
  expect(screen.queryByText(/For help, write to/)).toBeNull();
  fireEvent.click(row);
  await pass();
  expect(screen.getByText(/For help, write to/)).toBeInTheDocument();
  const link = screen.getByRole('link', { name: 'help@containai.ai' });
  expect(link).toHaveAttribute('href', 'mailto:help@containai.ai');
  // The page says the version too.
  expect(screen.getAllByText(`Zynkbot version ${VERSION}`).length).toBe(2);
});

test('on a computer the row is not there: About is at the top of the window', async () => {
  window.innerWidth = 1280;
  await start();
  expect(screen.queryByText(`Zynkbot version ${VERSION}`)).toBeNull();
  // Behind Advanced a computer has the help row and no About row; ZynkLink is outside it.
  fireEvent.click(screen.getByTitle('Open System Controls'));
  await pass();
  expect(screen.getByText("Other people's Zynkbots: files and chat")).toBeInTheDocument();
  expect(screen.queryByText('Help and documentation')).toBeNull();
  fireEvent.click(screen.getByText('Advanced').closest('button'));
  await pass();
  expect(screen.getByText('Help and documentation')).toBeInTheDocument();
  expect(screen.queryByText(`Zynkbot version ${VERSION}`)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'About' }));
  await pass();
  expect(screen.getByText(`Zynkbot version ${VERSION}`)).toBeInTheDocument();
  expect(screen.getByText(/For help, write to/)).toBeInTheDocument();
});
