import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import DietProgress from './DietProgress';

// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('./ControlsPage', () => ({ children, title }) => <div><h2>{title}</h2>{children}</div>);
const calls = () => mockInvoke.mock.calls.map((c) => c[0]);
beforeEach(() => {
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === 'diet_progress') return { goals: {}, days: [], weights: [] };
    if (cmd === 'diet_delete_history') return [12, 2];
    return null;
  });
});

// Matt, 2026-12-17: the whole history can be deleted, behind an "Are you sure?" that makes
// plain it is a deletion of data and not a fresh start.
test('Delete food log history asks first, says what goes, and Cancel deletes nothing', async () => {
  const notify = jest.fn();
  render(<DietProgress userId="u" notify={notify} onClose={() => {}} />);
  await waitFor(() => expect(calls()).toContain('diet_progress'));
  fireEvent.click(screen.getByRole('button', { name: 'Delete food log history' }));
  expect(screen.getByText('Are you sure?')).toBeInTheDocument();
  expect(screen.getByText(/deletes every food entry and every weight.*on your synced devices.*cannot be undone/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(screen.queryByText('Are you sure?')).not.toBeInTheDocument();
  expect(calls()).not.toContain('diet_delete_history');

  fireEvent.click(screen.getByRole('button', { name: 'Delete food log history' }));
  fireEvent.click(screen.getByRole('button', { name: 'Yes, delete my history' }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_delete_history', { userId: 'u' }));
  await waitFor(() => expect(notify).toHaveBeenCalledWith('Food log history deleted: 12 entries and 2 weights.'));
  expect(screen.queryByText('Are you sure?')).not.toBeInTheDocument();
});
