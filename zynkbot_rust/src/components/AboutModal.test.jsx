import React from 'react';
import { render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';
import AboutModal from './AboutModal';

// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
beforeEach(() => { mockInvoke.mockImplementation(async (cmd) => (cmd === 'app_version' ? '0.9.7-beta2 (build abc1234)' : null)); });
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: jest.fn() }));
jest.mock('./ControlsPage', () => ({ children, title }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), children);
});

test('About says which version this is, at the top', async () => {
  render(<AboutModal isOpen onClose={() => {}} />);
  expect(await screen.findByText('Zynkbot version 0.9.7-beta2 (build abc1234)')).toBeInTheDocument();
});

// The page says what Zynkbot is in the project's own present words (2026-12-19). The list it
// replaced said more than is true; these three claims and one name must not come back.
test('About opens with what Zynkbot is, and does not claim what is not so', async () => {
  const { container } = render(<AboutModal isOpen onClose={() => {}} />);
  expect(screen.getByText("An AI assistant whose memory and model live on your own devices, not on a company's servers.")).toBeInTheDocument();
  expect(screen.getByText('Free. The code is public.')).toBeInTheDocument();
  // What goes to a cloud model's company is said plainly.
  expect(screen.getByText(/what you ask it goes to the company that runs it, together with up to 30 of your memories, the ones the search finds closest to your question/)).toBeInTheDocument();
  const text = container.textContent;
  expect(text).not.toMatch(/zero trust/i);
  expect(text).not.toMatch(/not retained/i);
  expect(text).not.toMatch(/stored securely/i);
  expect(text).not.toMatch(/open[ -]source/i);
});
