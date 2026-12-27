import { makeSendTurns } from './sendTurns';

describe('sends, numbered, and Stop', () => {
  test('Stop marks the sends begun so far, and not the one that begins after it', () => {
    const t = makeSendTurns();
    const first = t.begin();
    expect(t.stopped(first)).toBe(false);
    t.stopAll();
    expect(t.stopped(first)).toBe(true);
    const second = t.begin();
    expect(t.stopped(second)).toBe(false);
    expect(t.stopped(first)).toBe(true);   // a new send does not take the stop back
  });

  test('only the newest send ends the waiting state', () => {
    const t = makeSendTurns();
    const first = t.begin();
    expect(t.newest(first)).toBe(true);
    t.stopAll();
    const second = t.begin();
    expect(t.newest(first)).toBe(false);   // the stopped one settles late and leaves the page alone
    expect(t.newest(second)).toBe(true);
  });

  test('Stop with nothing sent stops nothing', () => {
    const t = makeSendTurns();
    t.stopAll();
    expect(t.stopped(t.begin())).toBe(false);
  });
});
