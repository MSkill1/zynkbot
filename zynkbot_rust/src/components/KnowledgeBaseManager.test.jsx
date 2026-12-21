/* eslint-disable testing-library/no-node-access */
// The Knowledge Base page: the documents that are indexed, the files waiting in the folder,
// and indexing, removing and deleting them. It had no screen test of its own until
// 2026-12-21. The backend is stood in for; the documents are made up.
import React from 'react';
import { render, screen, fireEvent, waitFor, act, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import KnowledgeBaseManager from './KnowledgeBaseManager';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
const mockHeard = {};
jest.mock('@tauri-apps/api/event', () => ({ listen: async (name, fn) => { mockHeard[name] = fn; return () => { delete mockHeard[name]; }; } }));
const mockConfirm = jest.fn();
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: (...a) => mockConfirm(...a) }));
jest.mock('./Icon', () => () => null);

const KB = '/kb/u-sam';
let state;
const sent = (cmd) => mockInvoke.mock.calls.filter(c => c[0] === cmd);
const doc = (name, o = {}) => ({ id: name, file_name: name.split('/').pop(), file_path: `${KB}/${name}`, file_size: 2048, chunk_count: 4, indexed_at: '2026-12-01T10:00:00Z', status: 'indexed', ...o });
const file = (name, o = {}) => ({ name, path: `${KB}/${name}`, size: 512, modified: '2026-12-01T10:00:00Z', ...o });

beforeEach(() => {
  jest.clearAllMocks();
  localStorage.clear();
  Object.keys(mockHeard).forEach(k => delete mockHeard[k]);
  delete window.AndroidPaths;
  window.alert = jest.fn();
  mockConfirm.mockResolvedValue(true);
  state = { docs: [], files: [], fail: {} };
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (state.fail[cmd]) {
      const f = state.fail[cmd];
      if (typeof f === 'function') { const r = f(args); if (r) throw r; } else throw f;
    }
    switch (cmd) {
      case 'get_kb_folder_path': return KB;
      case 'list_kb_documents': return state.docs;
      // The folder holds every file; the page itself leaves out the indexed ones.
      case 'scan_knowledge_base': return [...state.docs.map(d => file(d.file_path.slice(KB.length + 1))), ...state.files];
      case 'index_kb_document': {
        if (state.hold) await state.hold;
        const f = state.files.find(x => x.path === args.filePath);
        if (f) { state.files = state.files.filter(x => x !== f); state.docs = [...state.docs, doc(f.name)]; }
        return null;
      }
      case 'remove_kb_document': {
        const d = state.docs.find(x => x.file_path === args.filePath);
        state.docs = state.docs.filter(x => x !== d);
        state.files = [...state.files, file(d.file_path.slice(KB.length + 1))];
        return null;
      }
      case 'delete_kb_file': state.docs = state.docs.filter(x => x.file_path !== args.filePath); state.files = state.files.filter(x => x.path !== args.filePath); return null;
      default: return null;
    }
  });
});

const open = async (props = {}) => {
  render(<KnowledgeBaseManager embedded userId="u-sam" {...props} />);
  await screen.findByText(/Available Files \(/);
};
const names = (cls) => Array.from(document.querySelectorAll(cls)).map(n => n.textContent);

test('an empty Knowledge Base says so and where files come from', async () => {
  await open();
  expect(screen.getByText('Indexed Documents (0)')).toBeInTheDocument();
  expect(screen.getByText('No documents indexed yet.')).toBeInTheDocument();
  expect(screen.getByText('Add files to your KB folder and index them below.')).toBeInTheDocument();
  expect(screen.getByText('Available Files (0)')).toBeInTheDocument();
  expect(screen.getByText('No new files found.')).toBeInTheDocument();
  expect(screen.getByText(KB)).toBeInTheDocument();
  // With one thing or none there is nothing to sort or find.
  expect(screen.queryByPlaceholderText('Find by name…')).not.toBeInTheDocument();
  expect(sent('get_kb_folder_path')[0][1]).toEqual({ userId: 'u-sam' });
  expect(sent('scan_knowledge_base')[0][1]).toEqual({ directory: KB });
});

test('indexed documents and waiting files are listed apart, each with its kind and size', async () => {
  state.docs = [doc('notes.txt', { file_size: 900, chunk_count: 2 }), doc('pump.pdf', { file_size: 3 * 1024 * 1024, chunk_count: 120, status: 'error' })];
  state.files = [file('new.md', { size: 2048 })];
  await open();
  expect(screen.getByText('Indexed Documents (2)')).toBeInTheDocument();
  expect(screen.getByText('Available Files (1)')).toBeInTheDocument();
  const notes = screen.getByText('notes.txt').closest('.kb-document-item');
  expect(within(notes).getByText('TXT')).toBeInTheDocument();
  expect(within(notes).getByText('900 B')).toBeInTheDocument();
  expect(within(notes).getByText('2 chunks')).toBeInTheDocument();
  const pump = screen.getByText('pump.pdf').closest('.kb-document-item');
  expect(within(pump).getByText('3.0 MB')).toBeInTheDocument();
  // Only a document that is not in order shows its state.
  expect(within(pump).getByText('error')).toBeInTheDocument();
  expect(within(notes).queryByText('indexed')).not.toBeInTheDocument();
  const waiting = screen.getByText('new.md').closest('.kb-file-item');
  expect(within(waiting).getByText('MD')).toBeInTheDocument();
  expect(within(waiting).getByText('2.0 KB')).toBeInTheDocument();
  // A file that is indexed already is not offered a second time.
  expect(names('.kb-file-name')).toEqual(['new.md']);
});

test('Index makes one waiting file searchable and moves it to the indexed list', async () => {
  state.files = [file('new.md')];
  await open();
  fireEvent.click(screen.getByText('Index'));
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Successfully indexed: new.md'));
  expect(sent('index_kb_document')[0][1]).toEqual({ userId: 'u-sam', filePath: `${KB}/new.md` });
  expect(await screen.findByText('Indexed Documents (1)')).toBeInTheDocument();
  expect(screen.getByText('Available Files (0)')).toBeInTheDocument();
});

test('while a file is indexed the page shows which one and how far it is, and no second one can be started', async () => {
  state.files = [file('new.md'), file('other.md')];
  let release;
  state.hold = new Promise(r => { release = r; });
  await open();
  fireEvent.click(screen.getAllByText('Index')[0]);
  expect(await screen.findByText('Indexing: new.md')).toBeInTheDocument();
  expect(screen.getByText('Preparing…')).toBeInTheDocument();
  await act(async () => { mockHeard['kb:indexing_progress']({ payload: { current: 3, total: 10 } }); });
  expect(screen.getByText('3 / 10 chunks')).toBeInTheDocument();
  screen.getAllByText('Index').forEach(b => expect(b.closest('button')).toBeDisabled());
  expect(screen.getByText(/Index All \(2\)/).closest('button')).toBeDisabled();
  await act(async () => { release(); });
  await waitFor(() => expect(screen.queryByText('Indexing: new.md')).not.toBeInTheDocument());
});

test('a file that cannot be indexed says why and stays where it was', async () => {
  state.files = [file('broken.pdf')];
  state.fail = { index_kb_document: 'no text could be read from it' };
  await open();
  fireEvent.click(screen.getByText('Index'));
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Failed to index broken.pdf: no text could be read from it'));
  expect(screen.getByText('Available Files (1)')).toBeInTheDocument();
  expect(screen.getByText('Index').closest('button')).not.toBeDisabled();
});

test('Index All asks first, goes through every waiting file, and counts the ones that failed', async () => {
  state.files = [file('a.txt'), file('b.txt'), file('c.txt')];
  state.fail = { index_kb_document: (args) => (args.filePath.endsWith('b.txt') ? 'unreadable' : null) };
  await open();
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(screen.getByText(/Index All \(3\)/));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/^Index all 3 files\?/);
  expect(sent('index_kb_document')).toHaveLength(0);

  fireEvent.click(screen.getByText(/Index All \(3\)/));
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Indexing complete!\n\nSuccess: 2\nErrors: 1'));
  expect(sent('index_kb_document').map(c => c[1].filePath)).toEqual([`${KB}/a.txt`, `${KB}/b.txt`, `${KB}/c.txt`]);
  expect(await screen.findByText('Indexed Documents (2)')).toBeInTheDocument();
  expect(screen.getByText(/Index All \(1\)/)).toBeInTheDocument();
});

test('removing a document from the index keeps its file, which is offered for indexing again', async () => {
  state.docs = [doc('notes.txt')];
  await open();
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(screen.getByTitle('Remove from index (keep the file)'));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toBe('Remove "notes.txt" from index?\n\nThis will delete all 4 chunks.\nThe file itself will not be deleted.');
  expect(sent('remove_kb_document')).toHaveLength(0);
  fireEvent.click(screen.getByTitle('Remove from index (keep the file)'));
  await waitFor(() => expect(sent('remove_kb_document')[0][1]).toEqual({ userId: 'u-sam', filePath: `${KB}/notes.txt` }));
  expect(await screen.findByText('Indexed Documents (0)')).toBeInTheDocument();
  expect(screen.getByText('Available Files (1)')).toBeInTheDocument();
  expect(names('.kb-file-name')).toEqual(['notes.txt']);
});

test('Delete asks first and says what it does; only a yes deletes the file', async () => {
  state.docs = [doc('notes.txt')];
  state.files = [file('new.md')];
  await open();
  const inDoc = within(screen.getByText('notes.txt').closest('.kb-document-item'));
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(inDoc.getByTitle('Delete the file from the Knowledge Base'));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/^Delete "notes\.txt" from the Knowledge Base\?\n\nThis removes it from the index and deletes the copy in the Knowledge Base folder\./);
  expect(sent('delete_kb_file')).toHaveLength(0);
  // A waiting file can be deleted too.
  fireEvent.click(within(screen.getByText('new.md').closest('.kb-file-item')).getByTitle('Delete the file from the Knowledge Base'));
  await waitFor(() => expect(sent('delete_kb_file')[0][1]).toEqual({ userId: 'u-sam', filePath: `${KB}/new.md` }));
  expect(await screen.findByText('Available Files (0)')).toBeInTheDocument();
  expect(screen.getByText('Indexed Documents (1)')).toBeInTheDocument();
});

test('a failed delete says why and nothing disappears from the page', async () => {
  state.docs = [doc('notes.txt')];
  state.fail = { delete_kb_file: 'the file is in use' };
  await open();
  fireEvent.click(screen.getByTitle('Delete the file from the Knowledge Base'));
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Failed to delete the file: the file is in use'));
  expect(screen.getByText('notes.txt')).toBeInTheDocument();
});

test('Re-index asks first and then indexes the same document again', async () => {
  state.docs = [doc('notes.txt')];
  await open();
  fireEvent.click(screen.getByTitle('Re-index document'));
  await waitFor(() => expect(sent('index_kb_document')).toHaveLength(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/^Re-index "notes\.txt"\?/);
  expect(sent('index_kb_document')[0][1]).toEqual({ userId: 'u-sam', filePath: `${KB}/notes.txt` });
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Successfully indexed: notes.txt'));
});

test('both lists can be sorted by name, size or date and searched by name; the sort is remembered', async () => {
  state.docs = [
    doc('beta.txt', { file_size: 100, indexed_at: '2026-12-03T10:00:00Z' }),
    doc('Alpha.txt', { file_size: 5000, indexed_at: '2026-12-01T10:00:00Z' }),
    doc('gamma.pdf', { file_size: 300, indexed_at: '2026-12-05T10:00:00Z' }),
  ];
  state.files = [file('zeta.md', { size: 10 }), file('alpha-draft.md', { size: 900 })];
  await open();
  expect(names('.kb-doc-name')).toEqual(['Alpha.txt', 'beta.txt', 'gamma.pdf']);
  expect(names('.kb-file-name')).toEqual(['alpha-draft.md', 'zeta.md']);
  fireEvent.click(screen.getByText('Size'));
  expect(names('.kb-doc-name')).toEqual(['Alpha.txt', 'gamma.pdf', 'beta.txt']);
  expect(names('.kb-file-name')).toEqual(['alpha-draft.md', 'zeta.md']);
  fireEvent.click(screen.getByText('Newest'));
  expect(names('.kb-doc-name')).toEqual(['gamma.pdf', 'beta.txt', 'Alpha.txt']);
  expect(localStorage.getItem('kb.sort')).toBe('newest');

  fireEvent.change(screen.getByPlaceholderText('Find by name…'), { target: { value: 'ALPHA' } });
  expect(screen.getByText('Indexed Documents (1 of 3)')).toBeInTheDocument();
  expect(screen.getByText('Available Files (1 of 2)')).toBeInTheDocument();
  expect(names('.kb-doc-name')).toEqual(['Alpha.txt']);
  fireEvent.change(screen.getByPlaceholderText('Find by name…'), { target: { value: 'nothing like it' } });
  expect(screen.getByText('No indexed document matches "nothing like it".')).toBeInTheDocument();
  expect(screen.getByText('No file matches "nothing like it".')).toBeInTheDocument();
});

test('the sort chosen last time is the one the page opens with', async () => {
  localStorage.setItem('kb.sort', 'size');
  state.docs = [doc('small.txt', { file_size: 10 }), doc('large.txt', { file_size: 9000 })];
  await open();
  expect(names('.kb-doc-name')).toEqual(['large.txt', 'small.txt']);
});

test('documents in a folder of their own sit under that folder, closed until it is tapped', async () => {
  state.docs = [doc('notes.txt'), doc('manuals/pump.pdf'), doc('manuals/old/valve.pdf')];
  await open();
  expect(screen.getByText('Documents')).toBeInTheDocument();
  expect(screen.getByText('notes.txt')).toBeInTheDocument();
  expect(screen.getByText('manuals')).toBeInTheDocument();
  expect(screen.queryByText('pump.pdf')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('manuals'));
  expect(screen.getByText('pump.pdf')).toBeInTheDocument();
  expect(screen.queryByText('valve.pdf')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('old'));
  expect(screen.getByText('valve.pdf')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Documents'));
  expect(screen.queryByText('notes.txt')).not.toBeInTheDocument();
});

test('a file sent from a linked device shows its indexing as it goes, and the page reloads when it is done', async () => {
  state.files = [file('manual.pdf')];
  await open();
  await waitFor(() => expect(mockHeard['zynklink:download:indexing']).toBeDefined());
  await act(async () => { mockHeard['zynklink:download:indexing']({ payload: { relative_path: 'folder\\manual.pdf', done: 2, total: 8 } }); });
  expect(screen.getByText(/Indexing 2 \/ 8 chunks/)).toBeInTheDocument();
  expect(screen.queryByText('Index')).not.toBeInTheDocument();
  state.docs = [doc('manual.pdf')];
  state.files = [];
  await act(async () => { mockHeard['zynklink:download:complete']({ payload: { relative_path: 'folder/manual.pdf' } }); });
  expect(await screen.findByText('Indexed Documents (1)')).toBeInTheDocument();
  expect(screen.getByText('Available Files (0)')).toBeInTheDocument();
});

test('Refresh reads the folder again', async () => {
  await open();
  state.files = [file('dropped-in.txt')];
  fireEvent.click(screen.getByText('🔄 Refresh'));
  expect(await screen.findByText('Available Files (1)')).toBeInTheDocument();
});

test('on a phone, files come in through the phone\'s own picker and one that cannot be copied is named', async () => {
  window.AndroidPaths = {
    pickDocuments: jest.fn(() => { setTimeout(() => window.__pickFilesResolve(['content://a', 'content://b']), 0); }),
    copyToKnowledgeBase: jest.fn((uri) => (uri.endsWith('a') ? `${KB}/a.pdf` : '')),
    getFileName: jest.fn(() => 'b.pdf'),
  };
  await open();
  expect(screen.getByText('Pick documents on this phone to add them, then index them.')).toBeInTheDocument();
  const add = screen.getAllByText('📂 Add files');
  expect(add).toHaveLength(2);
  state.files = [file('a.pdf')];
  fireEvent.click(add[0]);
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Could not import: b.pdf'));
  expect(window.AndroidPaths.copyToKnowledgeBase).toHaveBeenCalledWith('content://a', 'u-sam');
  expect(await screen.findByText('Available Files (1)')).toBeInTheDocument();
});

test('leaving the phone\'s picker without choosing is not an error', async () => {
  window.AndroidPaths = { pickDocuments: jest.fn(() => { setTimeout(() => window.__pickFilesReject('cancelled'), 0); }), copyToKnowledgeBase: jest.fn() };
  await open();
  fireEvent.click(screen.getAllByText('📂 Add files')[0]);
  await waitFor(() => expect(screen.getAllByText('📂 Add files')[0].closest('button')).not.toBeDisabled());
  expect(window.alert).not.toHaveBeenCalled();
  expect(window.AndroidPaths.copyToKnowledgeBase).not.toHaveBeenCalled();
});

test('as a window of its own it draws nothing while closed and has a title when open', async () => {
  const { container, rerender } = render(<KnowledgeBaseManager isOpen={false} onClose={() => {}} userId="u-sam" />);
  expect(container).toBeEmptyDOMElement();
  expect(sent('list_kb_documents')).toHaveLength(0);
  rerender(<KnowledgeBaseManager isOpen onClose={() => {}} userId="u-sam" />);
  expect(await screen.findByText('Knowledge Base Document Manager')).toBeInTheDocument();
  await screen.findByText(/Available Files \(/);
});

test('when the documents cannot be read the page says so', async () => {
  state.fail = { list_kb_documents: 'the database is busy' };
  render(<KnowledgeBaseManager embedded userId="u-sam" />);
  await waitFor(() => expect(window.alert).toHaveBeenCalledWith('Error loading data: the database is busy'));
});
