// Two faults a newcomer met in the first minutes (2026-12-26). "Open conversation" stood on
// every memory that names a conversation, also on the memories of the Einstein demo, which
// never had one: the button answered "That conversation has been deleted". And after a card
// about two memories that contradict each other was answered, the list in this window
// stayed as it was until the window was closed and opened again.
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import MemoryManagerModal from './MemoryManagerModal';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }));
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: () => Promise.resolve(true) }));
jest.mock('react-force-graph-2d', () => () => null);

const mem = (id, content, session_id) => ({ id, title: '', content, original_text: content, tags: '', namespace: 'personal', temporal_status: 'active', created_at: '2026-12-19T10:00:00Z', requested: false, expires_at: null, session_id });
let mems;
const width = window.innerWidth;
beforeEach(() => {
  for (const level of ['log', 'warn', 'error']) jest.spyOn(console, level).mockImplementation(() => {});
  localStorage.clear();
  window.innerWidth = 1280;
  mems = [mem(1, 'Sam plays the banjo.', 'talk-1'), mem(2, 'Einstein played the violin.', 'einstein-demo-session'), mem(3, 'Typed in by hand.', null)];
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'list_memories') return mems;
    if (cmd === 'find_memory_source') {
      const m = mems.find((x) => x.id === args.memoryId);
      return { session_id: m.session_id, session_exists: m.session_id === 'talk-1', session_title: null, message_id: null };
    }
    return undefined;
  });
});
afterEach(() => { window.innerWidth = width; jest.restoreAllMocks(); });

test('"Open conversation" stands only on a memory whose conversation exists', async () => {
  const onOpenConversation = jest.fn();
  render(<MemoryManagerModal isOpen onClose={() => {}} userId="u" onOpenConversation={onOpenConversation} />);
  fireEvent.click(await screen.findByText('Sam plays the banjo.'));
  fireEvent.click(await screen.findByText(/Open conversation/));
  expect(onOpenConversation).toHaveBeenCalledWith(expect.objectContaining({ id: 1 }));

  // A memory of the demo names a conversation that never existed.
  fireEvent.click(screen.getByText('Einstein played the violin.'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('find_memory_source', { memoryId: 2 }));
  await waitFor(() => expect(screen.queryByText(/Open conversation/)).not.toBeInTheDocument());

  // A memory that names none is not even asked about.
  fireEvent.click(screen.getByText('Typed in by hand.'));
  await waitFor(() => expect(screen.queryByText(/Open conversation/)).not.toBeInTheDocument());
  expect(mockInvoke).not.toHaveBeenCalledWith('find_memory_source', { memoryId: 3 });
});

test('the open window loads its list again when the app says the memories changed', async () => {
  const { rerender } = render(<MemoryManagerModal isOpen onClose={() => {}} userId="u" reloadKey={0} />);
  await screen.findByText('Sam plays the banjo.');
  const loads = () => mockInvoke.mock.calls.filter(([cmd]) => cmd === 'list_memories').length;
  expect(loads()).toBe(1);

  mems = [...mems, mem(4, 'Sam sold the banjo.', 'talk-1')];
  rerender(<MemoryManagerModal isOpen onClose={() => {}} userId="u" reloadKey={1} />);
  expect(await screen.findByText('Sam sold the banjo.')).toBeInTheDocument();
  expect(loads()).toBe(2);
  // In place: the list was never swapped for the "loading" line.
  expect(screen.getByText('Sam plays the banjo.')).toBeInTheDocument();
});
