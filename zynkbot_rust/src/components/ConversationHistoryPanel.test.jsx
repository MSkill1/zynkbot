/* eslint-disable testing-library/no-node-access, testing-library/no-container */
import React from 'react';
import { render, screen, fireEvent, waitFor, within, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import ConversationHistoryPanel from './ConversationHistoryPanel';

// Made-up threads. "now" is the conversation on screen: the word at its start, in the reply
// to that, and near its end, with other subjects between.
// The day before the tests run, so the threads sit in a group that is open (Today, Yesterday
// or This Week, by the time zone) whatever the date is. With a fixed date they slid into a
// closed month group a week later, and the Ctrl+F test stopped finding one (2026-12-16).
const DAY = new Date(Date.now() - 86400000).toISOString().slice(0, 10);
const at = (h) => `${DAY}T${String(h).padStart(2, '0')}:00:00Z`;
const session = (id, title, n, extra = {}) => ({
  id: n, session_id: id, user_id: 'u', title, started_at: at(8), last_active: at(9), message_count: n, model_backend: 'local',
  containment_mode: 'sovereign', pinned: false, ...extra,
});
const THREADS = {
  now: [
    { id: 11, role: 'user', content: 'a recipe for lentil soup please', created_at: at(8) },
    { id: 12, role: 'assistant', content: 'Lentil soup: 1 cup of LENTILs, 4 cups of stock.', created_at: at(8) },
    { id: 13, role: 'user', content: 'what is the tallest mountain', created_at: at(9) },
    { id: 14, role: 'assistant', content: 'Everest.', created_at: at(9) },
    { id: 15, role: 'user', content: 'and how long do the lentils keep', created_at: at(10) },
    { id: 16, role: 'assistant', content: 'Four days in the fridge.', created_at: at(10) },
  ],
  named: [
    { id: 21, role: 'user', content: 'what should I plant in March', created_at: at(7) },
    { id: 22, role: 'assistant', content: 'Peas and lettuce.', created_at: at(7) },
  ],
  older: [
    { id: 31, role: 'user', content: 'are lentils a legume', created_at: at(6) },
    { id: 32, role: 'assistant', content: 'Yes.', created_at: at(6) },
  ],
};
const PLAIN = [session('now', 'Supper', 6), session('named', 'Lentil soup ideas', 2), session('older', 'Legumes', 2)];
// The database's order for "lentil": the thread named for it, then by date.
const FOUND = [
  session('named', 'Lentil soup ideas', 2, { match_snippet: null, match_count: 0 }),
  session('now', 'Supper', 6, { match_snippet: 'and how long do the lentils keep', match_count: 3 }),
  session('older', 'Legumes', 2, { match_snippet: 'are lentils a legume', match_count: 1 }),
];

// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
const bridge = async (cmd, args) => {
  if (cmd === 'list_conversation_sessions') return PLAIN;
  if (cmd === 'search_conversations') return args.query === 'lentil' ? FOUND : [];
  if (cmd === 'get_conversation_messages') return THREADS[args.sessionId] || [];
  if (cmd === 'thread_pictures') return mockPictures[args.sessionId] || [];
  if (cmd === 'set_session_pinned') return true;
  throw new Error('unexpected ' + cmd);
};
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
// Pictures a thread keeps, by thread; none unless a test puts some here.
const mockPictures = {};
// What the panel listens for, so a test can say "a sync just changed the threads".
const mockHeard = {};
jest.mock('@tauri-apps/api/event', () => ({ listen: async (name, fn) => { mockHeard[name] = fn; return () => { delete mockHeard[name]; }; } }));
jest.mock('./SealedCopy', () => () => null);

// jsdom lays nothing out. Give the scrolled box a height of 600 and every message a place:
// message N stands 100 × N pixels down the thread, wherever the box is scrolled to.
const boxOf = (el) => { let n = el; while (n && !(n.style && n.style.overflowY === 'auto')) n = n.parentElement; return n; };
let restore = [];
let pushedDown = 0; // how far a picture that has arrived moved every message down
beforeEach(() => {
  mockInvoke.mockImplementation(bridge);
  pushedDown = 0;
  Object.keys(mockPictures).forEach((k) => delete mockPictures[k]);
  const rect = jest.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function place() {
    const holder = this.closest('[data-msg-id]');
    if (!holder) return { top: 0, height: 600 };
    const box = boxOf(holder);
    return { top: Number(holder.getAttribute('data-msg-id')) * 100 + pushedDown - (box ? box.scrollTop : 0), height: 20 };
  });
  const heights = { clientHeight: 600, scrollHeight: 5000 };
  const saved = Object.keys(heights).map((k) => [k, Object.getOwnPropertyDescriptor(HTMLElement.prototype, k)]);
  Object.keys(heights).forEach((k) => Object.defineProperty(HTMLElement.prototype, k, { configurable: true, get() { return heights[k]; } }));
  restore = [() => rect.mockRestore(), () => saved.forEach(([k, d]) => { if (d) Object.defineProperty(HTMLElement.prototype, k, d); else delete HTMLElement.prototype[k]; })];
});
afterEach(() => { restore.forEach((f) => f()); });

const open = (props = {}) => render(
  <ConversationHistoryPanel isOpen onClose={() => {}} userId="u" containmentMode="sovereign" onResume={() => {}} currentSessionId="now" {...props} />,
);
const box = (container) => boxOf(container.querySelector('[data-msg-id]')) || container.querySelector('.conv-history-panel > div:nth-child(3)');
const search = async (text) => {
  fireEvent.change(screen.getByPlaceholderText('Search conversations...'), { target: { value: text } });
  await waitFor(() => expect(mockInvoke.mock.calls.some((c) => c[0] === 'search_conversations' && c[1].query === text)).toBe(true));
};
const bar = () => screen.queryByRole('group', { name: 'Matches in this conversation' });
const outlined = (container) => [...container.querySelectorAll('[data-msg-id]')].filter((b) => b.style.outline).map((b) => Number(b.getAttribute('data-msg-id')));

test('a search lists the conversation on screen first and says in how many messages the text was found', async () => {
  const { container } = open();
  await search('lentil');
  await screen.findByText('Results');
  // The headings and the threads, in the order they are drawn.
  const text = container.textContent;
  const order = ['Current thread', 'Supper', 'Results', 'Lentil soup ideas', 'Legumes'].map((t) => text.indexOf(t));
  expect(order.every((i) => i >= 0)).toBe(true);
  expect([...order].sort((a, b) => a - b)).toEqual(order);
  expect(screen.getAllByText('Supper')).toHaveLength(1);
  // "6 messages, found in 3" beside the thread on screen; nothing of the kind for a thread found by its name alone.
  expect(screen.getByText(', found in 3')).toBeInTheDocument();
  expect(screen.getByText(', found in 1')).toBeInTheDocument();
  expect(screen.queryByText(', found in 0')).not.toBeInTheDocument();
  // A flat list while searching: the headings are not drop-downs that could hide a result.
  expect(screen.queryByRole('button', { name: /Current thread/ })).not.toBeInTheDocument();
});

test('a result opens at its newest match, the bar steps to the older ones, and the X clears the marking', async () => {
  const { container } = open();
  await search('lentil');
  fireEvent.click(await screen.findByText('Supper'));
  await waitFor(() => expect(bar()).toBeInTheDocument());
  expect(within(bar()).getByText('1 of 3')).toBeInTheDocument();
  expect(bar().textContent).toContain('“lentil”');
  // Every message that holds the text has it marked as it is written there; the shown match is the newest.
  expect([...container.querySelectorAll('mark')].map((m) => m.textContent)).toEqual(['lentil', 'Lentil', 'LENTIL', 'lentil']);
  expect(outlined(container)).toEqual([15]);
  // Scrolled to that message's word (1500 px down, put in the middle of 600), not to the foot (5000).
  expect(box(container).scrollTop).toBe(1210);
  expect(within(bar()).getByRole('button', { name: 'Newer match' })).toBeDisabled();

  fireEvent.click(within(bar()).getByRole('button', { name: 'Older match' }));
  expect(within(bar()).getByText('2 of 3')).toBeInTheDocument();
  expect(outlined(container)).toEqual([12]);
  expect(box(container).scrollTop).toBe(910);
  fireEvent.click(within(bar()).getByRole('button', { name: 'Older match' }));
  expect(within(bar()).getByText('3 of 3')).toBeInTheDocument();
  expect(outlined(container)).toEqual([11]);
  expect(within(bar()).getByRole('button', { name: 'Older match' })).toBeDisabled();
  fireEvent.click(within(bar()).getByRole('button', { name: 'Newer match' }));
  expect(within(bar()).getByText('2 of 3')).toBeInTheDocument();

  // Cleared: no bar, no marks, and the thread stays where it was.
  const where = box(container).scrollTop;
  fireEvent.click(within(bar()).getByRole('button', { name: 'Clear the marking' }));
  expect(bar()).not.toBeInTheDocument();
  expect(container.querySelectorAll('mark')).toHaveLength(0);
  expect(outlined(container)).toEqual([]);
  expect(box(container).scrollTop).toBe(where);
  expect(screen.getByText('Lentil soup: 1 cup of LENTILs, 4 cups of stock.')).toBeInTheDocument();
});

test('a picture that arrives above the match does not push the match out of sight', async () => {
  mockPictures.now = [{ message_id: 11, images: [{ base64: 'AAAA', mimeType: 'image/png' }] }];
  const { container } = open();
  await search('lentil');
  fireEvent.click(await screen.findByText('Supper'));
  await waitFor(() => expect(bar()).toBeInTheDocument());
  expect(box(container).scrollTop).toBe(1210);
  // The picture under the first message is read in and takes 126 px: everything below moves down.
  pushedDown = 126;
  fireEvent.load(container.querySelector('img'));
  expect(box(container).scrollTop).toBe(1336);
  // With the marking cleared a picture moves nothing.
  fireEvent.click(within(bar()).getByRole('button', { name: 'Clear the marking' }));
  pushedDown = 300;
  fireEvent.load(container.querySelector('img'));
  expect(box(container).scrollTop).toBe(1336);
});

test('a sync or a pin during a search reads the results again, not every thread', async () => {
  open();
  await search('lentil');
  await screen.findByText(', found in 3');
  const calls = (cmd) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).length;
  const [listed, searched] = [calls('list_conversation_sessions'), calls('search_conversations')];
  await waitFor(() => expect(mockHeard['zynksync-threads-changed']).toBeDefined());
  act(() => { mockHeard['zynksync-threads-changed'](); });
  await waitFor(() => expect(calls('search_conversations')).toBe(searched + 1));
  fireEvent.click((await screen.findAllByTitle('Pin to top'))[0]);
  await waitFor(() => expect(calls('search_conversations')).toBe(searched + 2));
  expect(calls('list_conversation_sessions')).toBe(listed);
  expect(await screen.findByText(', found in 3')).toBeInTheDocument();
});

test('Back returns to the results with the text still in the box', async () => {
  open();
  await search('lentil');
  fireEvent.click(await screen.findByText('Legumes'));
  await waitFor(() => expect(bar()).toBeInTheDocument());
  expect(within(bar()).getByText('1 of 1')).toBeInTheDocument();
  expect(within(bar()).getByRole('button', { name: 'Older match' })).toBeDisabled();
  expect(within(bar()).getByRole('button', { name: 'Newer match' })).toBeDisabled();
  fireEvent.click(screen.getByText('← Back'));
  expect(bar()).not.toBeInTheDocument();
  expect(screen.getByPlaceholderText('Search conversations...')).toHaveValue('lentil');
  expect(screen.getByText(', found in 3')).toBeInTheDocument();
});

test('a thread opened with nothing typed opens at its last message, with no bar and no marks', async () => {
  const { container } = open();
  fireEvent.click(await screen.findByText('Supper'));
  await screen.findByText('Four days in the fridge.');
  expect(bar()).not.toBeInTheDocument();
  expect(container.querySelectorAll('mark')).toHaveLength(0);
  expect(outlined(container)).toEqual([]);
  expect(box(container).scrollTop).toBe(5000);
});

test('a thread found by its name alone opens as it always did', async () => {
  const { container } = open();
  await search('lentil');
  fireEvent.click(await screen.findByText('Lentil soup ideas'));
  await screen.findByText('Peas and lettuce.');
  expect(bar()).not.toBeInTheDocument();
  expect(container.querySelectorAll('mark')).toHaveLength(0);
  expect(box(container).scrollTop).toBe(5000);
});

test('opening a result puts the keyboard away, and so does Enter in the search box', async () => {
  open();
  const input = screen.getByPlaceholderText('Search conversations...');
  input.focus();
  await search('lentil');
  expect(document.activeElement).toBe(input);
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(document.activeElement).not.toBe(input);
  input.focus();
  fireEvent.click(await screen.findByText('Supper'));
  expect(document.activeElement).not.toBe(input);
  await waitFor(() => expect(bar()).toBeInTheDocument());
});

test('Ctrl+F asks the page to open the panel and puts the cursor in the search box', async () => {
  const onOpen = jest.fn();
  const props = { onClose: () => {}, onOpen, userId: 'u', containmentMode: 'sovereign', onResume: () => {}, currentSessionId: 'now' };
  const { rerender } = render(<ConversationHistoryPanel isOpen={false} {...props} />);
  fireEvent.keyDown(window, { key: 'f' });
  fireEvent.keyDown(window, { key: 'f', ctrlKey: true, shiftKey: true });
  expect(onOpen).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: 'f', ctrlKey: true });
  expect(onOpen).toHaveBeenCalledTimes(1);
  rerender(<ConversationHistoryPanel isOpen {...props} />);
  await waitFor(() => expect(document.activeElement).toBe(screen.getByPlaceholderText('Search conversations...')));

  // From an opened thread it goes back to the list, where the box is.
  fireEvent.click(await screen.findByText('Legumes'));
  await screen.findByText('are lentils a legume');
  fireEvent.keyDown(window, { key: 'F', metaKey: true });
  await waitFor(() => expect(document.activeElement).toBe(screen.getByPlaceholderText('Search conversations...')));
});

test('reopened with a text still in the box, the panel shows that search at once', async () => {
  const props = { onClose: () => {}, userId: 'u', containmentMode: 'sovereign', onResume: () => {}, currentSessionId: 'now' };
  const { rerender } = render(<ConversationHistoryPanel isOpen {...props} />);
  await search('lentil');
  await screen.findByText(', found in 3');
  rerender(<ConversationHistoryPanel isOpen={false} {...props} />);
  const calls = (cmd) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).length;
  const [listed, searched] = [calls('list_conversation_sessions'), calls('search_conversations')];
  rerender(<ConversationHistoryPanel isOpen {...props} />);
  expect(screen.getByPlaceholderText('Search conversations...')).toHaveValue('lentil');
  await waitFor(() => expect(calls('search_conversations')).toBeGreaterThan(searched));
  expect(calls('list_conversation_sessions')).toBe(listed);
  expect(await screen.findByText(', found in 3')).toBeInTheDocument();
});

test('Ctrl+F is left alone while a page is open over the app', () => {
  const onOpen = jest.fn();
  render(
    <div>
      <div role="dialog" aria-label="Kitchen" />
      <ConversationHistoryPanel isOpen={false} onClose={() => {}} onOpen={onOpen} userId="u" containmentMode="sovereign" currentSessionId="now" />
    </div>
  );
  fireEvent.keyDown(window, { key: 'f', ctrlKey: true });
  expect(onOpen).not.toHaveBeenCalled();
});

test('Ctrl+F does nothing where there is no history to search (HIPAA mode)', () => {
  const onOpen = jest.fn();
  render(<ConversationHistoryPanel isOpen={false} onClose={() => {}} onOpen={onOpen} userId="u" containmentMode="hipaa" currentSessionId="now" />);
  fireEvent.keyDown(window, { key: 'f', ctrlKey: true });
  expect(onOpen).not.toHaveBeenCalled();
});
