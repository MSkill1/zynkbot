import { closedElsewhere, makeClosedWatch, askAboutShownThread, CLOSED_ELSEWHERE_NOTICE } from './closedElsewhere';

// The page as App.jsx hands it over: a thread with messages on an idle device.
const idle = (sessionId = 't1', more = {}) => ({ sessionId, count: 4, isLoading: false, hasDraft: false, editing: false, voice: false, ...more });
// One question to the backend and its answer, with nothing happening in between.
const ask = (w, closed, page = idle()) => w.answer(w.mark(), page.sessionId, closed, page);

test('the notice says where the conversation went', () => {
  expect(CLOSED_ELSEWHERE_NOTICE).toBe('This conversation was closed on another device. It is in History.');
});

test('a thread seen open here and closed on another device clears an idle device', () => {
  const w = makeClosedWatch();
  w.adopted('t1');                       // it came up here as the latest open thread
  expect(ask(w, false)).toBe('open');
  expect(ask(w, true)).toBe('clear');    // New was pressed on another device
  expect(ask(w, true)).toBe('leave');    // once: nothing is cleared twice
});

test('a closed thread opened from History to read is left alone', () => {
  const w = makeClosedWatch();
  w.adopted('t1');
  w.changed();                           // History put a closed thread on screen
  expect(ask(w, true, idle('old'))).toBe('leave');
  expect(ask(w, true, idle('old'))).toBe('leave');
  // Written in on another device it is open again and seen so; a New after that clears it.
  expect(ask(w, false, idle('old'))).toBe('open');
  expect(ask(w, true, idle('old'))).toBe('clear');
});

test('a thread this device has just written in is not cleared by a close that only looks newer', () => {
  const w = makeClosedWatch();
  w.adopted('t1');
  expect(ask(w, false)).toBe('open');
  w.wrote();                             // this device sends a message
  // Another device's clock runs ahead: its earlier close reads as newer than the message.
  expect(ask(w, true)).toBe('leave');
  expect(ask(w, true)).toBe('leave');
  // The next message here moves past that close: open, seen open, and a real New clears it.
  w.wrote();
  expect(ask(w, false)).toBe('open');
  expect(ask(w, true)).toBe('clear');
});

test('a device in use is left alone and clears once it is idle', () => {
  for (const busy of [{ hasDraft: true }, { editing: true }, { voice: true }]) {
    const w = makeClosedWatch();
    w.adopted('t1');
    expect(ask(w, true, idle('t1', busy))).toBe('leave');
    expect(ask(w, true)).toBe('clear');
  }
});

test('a device whose own reply is under way is left alone, and its message keeps the thread', () => {
  const w = makeClosedWatch();
  w.adopted('t1');
  w.wrote();                                                          // the reply starts
  expect(ask(w, true, idle('t1', { isLoading: true }))).toBe('leave');
  expect(ask(w, true)).toBe('leave');                                 // and after it: this device wrote last
});

test('an empty conversation is never cleared', () => {
  const w = makeClosedWatch();
  w.adopted('t1');
  expect(ask(w, true, idle('t1', { count: 0 }))).toBe('leave');
});

test('an answer is dropped when this device wrote, or the screen changed, while the question was out', () => {
  const w = makeClosedWatch();
  w.adopted('t1');
  let mark = w.mark();
  w.wrote();                                               // sent while the backend was being asked
  expect(w.answer(mark, 't1', false, idle())).toBe('leave');
  expect(ask(w, true)).toBe('leave');                      // so it was not remembered as open
  expect(ask(w, false)).toBe('open');
  mark = w.mark();
  expect(w.answer(mark, 't1', true, idle('t2'))).toBe('leave');   // another thread is on screen by now
  expect(ask(w, true)).toBe('clear');                      // the first thread is still known as seen open
});

test('an open answer read while a reply is under way is not remembered', () => {
  const w = makeClosedWatch();
  expect(ask(w, false, idle('t1', { isLoading: true }))).toBe('leave');
  expect(ask(w, true)).toBe('leave');
});

test('seeing one thread open says nothing about another', () => {
  const w = makeClosedWatch();
  w.adopted('t1');
  expect(ask(w, true, idle('t2'))).toBe('leave');
});

test('the bare rule: every condition is needed', () => {
  const all = { closed: true, seenOpen: true, count: 2, isLoading: false, hasDraft: false, editing: false, voice: false };
  expect(closedElsewhere(all)).toBe('clear');
  expect(closedElsewhere({ ...all, closed: false })).toBe('open');
  for (const off of [{ seenOpen: false }, { count: 0 }, { isLoading: true }, { hasDraft: true }, { editing: true }, { voice: true }]) {
    expect(closedElsewhere({ ...all, ...off })).toBe('leave');
  }
});

// The whole question as App.jsx puts it, with the backend and the screen stood in for.
describe('one question about the thread on screen', () => {
  const setup = (page = { userId: 'u1', ...idle() }) => {
    const live = { ...page };
    const w = makeClosedWatch();
    const clear = jest.fn(() => { live.sessionId = 'fresh'; live.count = 0; });
    return { live, w, clear, page: () => live };
  };

  test('closed on another device: the screen is cleared once, and the backend was asked about this thread', async () => {
    const { w, clear, page } = setup();
    w.adopted('t1');
    const ask = jest.fn().mockResolvedValue(true);
    await expect(askAboutShownThread(w, page, ask, clear)).resolves.toBe(true);
    expect(ask).toHaveBeenCalledWith('t1', 'u1');
    expect(clear).toHaveBeenCalledTimes(1);
    // The empty conversation that took its place is not asked about.
    await expect(askAboutShownThread(w, page, ask, clear)).resolves.toBe(false);
    expect(ask).toHaveBeenCalledTimes(1);
    expect(clear).toHaveBeenCalledTimes(1);
  });

  test('still open: nothing is cleared, and a later close is', async () => {
    const { w, clear, page } = setup();
    await expect(askAboutShownThread(w, page, jest.fn().mockResolvedValue(false), clear)).resolves.toBe(false);
    expect(clear).not.toHaveBeenCalled();
    await expect(askAboutShownThread(w, page, jest.fn().mockResolvedValue(true), clear)).resolves.toBe(true);
  });

  test('a message sent here while the question was out keeps the thread', async () => {
    const { live, w, clear, page } = setup();
    w.adopted('t1');
    let answer;
    const ask = jest.fn(() => new Promise((resolve) => { answer = resolve; }));
    const asked = askAboutShownThread(w, page, ask, clear);
    w.wrote(); live.isLoading = true;      // Send was pressed before the answer came back
    answer(true);
    await expect(asked).resolves.toBe(false);
    expect(clear).not.toHaveBeenCalled();
  });

  test('a draft typed while the question was out keeps the thread until the device is idle', async () => {
    const { live, w, clear, page } = setup();
    w.adopted('t1');
    let answer;
    const asked = askAboutShownThread(w, page, () => new Promise((resolve) => { answer = resolve; }), clear);
    live.hasDraft = true;
    answer(true);
    await expect(asked).resolves.toBe(false);
    live.hasDraft = false;
    await expect(askAboutShownThread(w, page, jest.fn().mockResolvedValue(true), clear)).resolves.toBe(true);
  });

  test('a backend that cannot answer changes nothing', async () => {
    const { w, clear, page } = setup();
    w.adopted('t1');
    const warn = jest.spyOn(console, 'warn').mockImplementation(() => {});
    await expect(askAboutShownThread(w, page, jest.fn().mockRejectedValue('no database'), clear)).resolves.toBe(false);
    warn.mockRestore();
    expect(clear).not.toHaveBeenCalled();
    await expect(askAboutShownThread(w, page, jest.fn().mockResolvedValue(true), clear)).resolves.toBe(true);
  });

  test('before the user is known, and with nothing on screen, the backend is not asked', async () => {
    const ask = jest.fn().mockResolvedValue(true);
    const a = setup({ userId: null, ...idle() });
    await expect(askAboutShownThread(a.w, a.page, ask, a.clear)).resolves.toBe(false);
    const b = setup({ userId: 'u1', ...idle('t1', { count: 0 }) });
    await expect(askAboutShownThread(b.w, b.page, ask, b.clear)).resolves.toBe(false);
    expect(ask).not.toHaveBeenCalled();
  });
});
