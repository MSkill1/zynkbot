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
