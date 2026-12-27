// Forgetting a subject from the Memory Manager (2026-12-19): search for a word, Select All,
// delete. A phone had a check box on each memory and no Select All; and memories checked
// under one search stayed checked, out of sight, under the next.
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import MemoryManagerModal from './MemoryManagerModal';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }));
// A plain function: react-scripts resets jest.fn() stand-ins before each test.
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: () => Promise.resolve(true) }));
jest.mock('react-force-graph-2d', () => () => null);

const mem = (id, content) => ({ id, title: '', content, original_text: content, tags: '', namespace: 'personal', temporal_status: 'active', created_at: '2026-12-19T10:00:00Z', requested: false, expires_at: null });
let mems;
const width = window.innerWidth;
beforeEach(() => {
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  localStorage.clear();
  mems = [mem(1, 'Sam plays the banjo.'), mem(2, 'The dog is called Biscuit.'), mem(3, 'Biscuit is afraid of the banjo.')];
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'list_memories') return mems;
    if (cmd === 'delete_memory') { mems = mems.filter((m) => m.id !== args.memoryId); return null; }
    return undefined;
  });
});
afterEach(() => { window.innerWidth = width; jest.restoreAllMocks(); });

const open = async () => {
  render(<MemoryManagerModal isOpen onClose={() => {}} userId="u" />);
  await screen.findByText('The dog is called Biscuit.');
};

test('on a phone: search a word, Select All, the trash can, and only what was found is deleted', async () => {
  window.innerWidth = 400;
  await open();
  expect(screen.getByText(/To forget a whole subject, search for a word \(keto, for example\), check Select All, then tap the trash can\./)).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('Search memories...'), { target: { value: 'banjo' } });
  expect(screen.getByText('Memories (2)')).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Select All'));
  fireEvent.click(screen.getByText(/🗑️ \(2\)/));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('delete_memory', { memoryId: 3 }));
  expect(mockInvoke).toHaveBeenCalledWith('delete_memory', { memoryId: 1 });
  expect(mockInvoke).not.toHaveBeenCalledWith('delete_memory', { memoryId: 2 });
});

test('a changed search drops the check marks, so nothing out of sight is deleted', async () => {
  window.innerWidth = 400;
  await open();
  fireEvent.change(screen.getByPlaceholderText('Search memories...'), { target: { value: 'banjo' } });
  fireEvent.click(screen.getByLabelText('Select All'));
  expect(screen.getByText(/🗑️ \(2\)/)).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('Search memories...'), { target: { value: 'dog' } });
  expect(screen.getByText('Memories (1)')).toBeInTheDocument();
  expect(screen.queryByText(/🗑️ \(/)).not.toBeInTheDocument();
  expect(screen.getByLabelText('Select All')).not.toBeChecked();
});

test('on a computer the same line stands over the list, naming its Delete button', async () => {
  window.innerWidth = 1280;
  await open();
  expect(screen.getByText(/check Select All, then press Delete\./)).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('Search memories...'), { target: { value: 'banjo' } });
  fireEvent.click(screen.getByLabelText('Select All'));
  expect(screen.getByText(/Delete \(2\)/)).toBeInTheDocument();
});
