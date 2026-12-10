import { webcrypto, createHash } from 'crypto';
import { WORDS, SKIPPED, OFFERED, suggestPassphrase } from './passphraseWords';

// The words and the picking behind "Suggest one" in the backup key window (2026-12-09).

// The app's web view has crypto.getRandomValues; the page these tests run in (jsdom 16)
// does not, so it is lent Node's, which is the same call.
beforeAll(() => {
  if (!window.crypto?.getRandomValues) Object.defineProperty(window, 'crypto', { value: webcrypto, configurable: true });
});
afterEach(() => { jest.restoreAllMocks(); });

// A random source that hands out these values one at a time, in the way
// crypto.getRandomValues fills the array it is given.
const source = (...values) => jest.fn((arr) => { arr[0] = values.shift(); return arr; });

test('the list is the EFF short list: 1,296 different lower-case words of three to five characters', () => {
  expect(WORDS).toHaveLength(1296);
  expect(new Set(WORDS).size).toBe(1296);
  expect(WORDS.filter((w) => !/^[a-z-]+$/.test(w))).toEqual([]);
  expect(WORDS.filter((w) => w.length < 3 || w.length > 5)).toEqual([]);
  // In the list's own order, which is alphabetical.
  expect(WORDS[0]).toBe('acid');
  expect(WORDS[1295]).toBe('zoom');
  expect([...WORDS].sort()).toEqual(WORDS);
});

// The notice at the top of passphraseWords.js says the words are unchanged, and a word
// respelled would be another passphrase for whoever wrote the old spelling down. This is
// the SHA-256 of the 1,296 words of the EFF's file (dice numbers left out) joined by line
// feeds, worked out from the file as fetched on 2026-12-09.
test('the list is the EFF list word for word', () => {
  const digest = createHash('sha256').update(WORDS.join('\n')).digest('hex');
  expect(digest).toBe('3680fb8483e03eab3067f20ef8b8848a086006b25981b0df6c8bdc603c4ed55e');
});

// Eleven words are passed over when words are picked; the list keeps them (the two tests
// above), because the notice says it is unchanged.
test('words that sound alike, and ones a person might not want to be handed, are in the list and never offered', () => {
  expect(SKIPPED).toEqual(['yo-yo', 'yoyo', 'boney', 'bony', 'aids', 'grope', 'islam', 'pagan', 'panty', 'thong', 'trump']);
  expect(SKIPPED.filter((w) => !WORDS.includes(w))).toEqual([]);
  expect(OFFERED).toHaveLength(1285);
  expect(OFFERED.filter((w) => SKIPPED.includes(w))).toEqual([]);
  expect(OFFERED).toEqual(WORDS.filter((w) => !SKIPPED.includes(w)));
  // No word is left that needs anything but the 26 letters: the one hyphen went with "yo-yo".
  expect(OFFERED.filter((w) => !/^[a-z]+$/.test(w))).toEqual([]);
});

test('a suggestion is five of the offered words with single spaces between them', () => {
  const offered = new Set(OFFERED);
  for (let i = 0; i < 200; i += 1) {
    const suggested = suggestPassphrase();
    expect(suggested).toMatch(/^[a-z]+( [a-z]+){4}$/);
    expect(suggested.split(' ').filter((w) => !offered.has(w))).toEqual([]);
  }
});

test('the words come from the system random source, never from Math.random', () => {
  const system = jest.spyOn(window.crypto, 'getRandomValues');
  const predictable = jest.spyOn(Math, 'random');
  const seen = new Set();
  for (let i = 0; i < 20; i += 1) seen.add(suggestPassphrase());
  expect(system).toHaveBeenCalled();
  expect(predictable).not.toHaveBeenCalled();
  // Twenty suggestions all alike would be a source that gives nothing.
  expect(seen.size).toBeGreaterThan(1);
});

test('the number of words asked for is the number given', () => {
  expect(suggestPassphrase(1).split(' ')).toHaveLength(1);
  expect(suggestPassphrase(3).split(' ')).toHaveLength(3);
  expect(suggestPassphrase(8).split(' ')).toHaveLength(8);
  expect(suggestPassphrase(0)).toBe('');
  expect(suggestPassphrase(4, source(0, 1, 2, 3))).toBe('acid acorn acre acts');
});

test('the source is handed one 16-bit number to fill at a time, and a value kept picks the word at its remainder', () => {
  const fill = source(0, 1284, 1285);
  expect(suggestPassphrase(3, fill)).toBe('acid zoom acid');
  expect(fill).toHaveBeenCalledTimes(3);
  const handed = fill.mock.calls[0][0];
  expect(handed).toBeInstanceOf(Uint16Array);
  expect(handed).toHaveLength(1);
  // 65,534 is the last value kept: 51 whole laps of the offered words end there.
  expect(suggestPassphrase(1, source(65534))).toBe('zoom');
  // The place of a skipped word is taken by the next one offered: "aide" is followed by "aim".
  const aide = OFFERED.indexOf('aide');
  expect(WORDS[WORDS.indexOf('aide') + 1]).toBe('aids');
  expect(suggestPassphrase(2, source(aide, aide + 1))).toBe('aide aim');
});

test('a value in the part lap at the top is thrown away and the next one used', () => {
  const fill = source(65535, 65535, 1286);
  expect(suggestPassphrase(1, fill)).toBe(OFFERED[1]);
  expect(fill).toHaveBeenCalledTimes(3);
  // The same in the middle of a passphrase: the word after it is not lost.
  expect(suggestPassphrase(2, source(5, 65535, 6))).toBe(`${OFFERED[5]} ${OFFERED[6]}`);
});

test('every offered word has the same number of values, so none is more likely than another, and a skipped word has none', () => {
  const times = new Map(WORDS.map((w) => [w, 0]));
  let thrownAway = 0;
  for (let value = 0; value < 65536; value += 1) {
    let asked = 0;
    const word = suggestPassphrase(1, (arr) => { arr[0] = asked === 0 ? value : 0; asked += 1; });
    if (asked === 1) times.set(word, times.get(word) + 1);
    else thrownAway += 1;
  }
  expect(thrownAway).toBe(1);
  expect([...new Set(OFFERED.map((w) => times.get(w)))]).toEqual([51]);
  expect([...new Set(SKIPPED.map((w) => times.get(w)))]).toEqual([0]);
});
