import {
  foldAscii, phraseOf, findRanges, markedPieces, matchingIds, clampPlace, matchAt, stepPlace,
  placeLabel, foundInLabel, resultGroups, scrollTopToShow,
} from './findInThread';

const thread = [
  { id: 11, role: 'user', content: 'a recipe for lentil soup please' },
  { id: 12, role: 'assistant', content: 'Lentil soup: 1 cup of LENTILs, 4 cups of stock.' },
  { id: 13, role: 'user', content: 'what is the tallest mountain' },
  { id: 14, role: 'assistant', content: 'Everest.' },
  { id: 15, role: 'user', content: 'and how long do the lentils keep' },
  { id: 16, role: 'assistant', content: 'Four days in the fridge.' },
];

test('case is ignored for the plain letters only, as the database ignores it', () => {
  expect(foldAscii('LENTILs and Éclairs')).toBe('lentils and Éclairs');
  expect(foldAscii('İ').length).toBe(1);
  expect(findRanges('An Éclair, an éclair', 'éclair')).toEqual([[14, 20]]);
  expect(findRanges('An Éclair, an éclair', 'ÉCLAIR')).toEqual([[3, 9]]);
  expect(foldAscii(null)).toBe('');
});

test('the typed text is one phrase, trimmed, found wherever it stands', () => {
  expect(phraseOf('  lentil soup ')).toBe('lentil soup');
  expect(findRanges('Lentil soup: lentil  soup, LENTIL SOUP', ' lentil soup ')).toEqual([[0, 11], [27, 38]]);
  expect(findRanges('aaaa', 'aa')).toEqual([[0, 2], [2, 4]]);
  expect(findRanges('battery at 100% now, 100 percent', '100%')).toEqual([[11, 15]]);
  expect(findRanges('anything', '   ')).toEqual([]);
  expect(findRanges(undefined, 'x')).toEqual([]);
});

test('a message is cut into marked and unmarked pieces that add up to the message', () => {
  const text = 'Lentil soup: 1 cup of LENTILs.';
  const pieces = markedPieces(text, 'lentil');
  expect(pieces).toEqual([
    { text: 'Lentil', hit: true }, { text: ' soup: 1 cup of ', hit: false },
    { text: 'LENTIL', hit: true }, { text: 's.', hit: false },
  ]);
  expect(pieces.map((p) => p.text).join('')).toBe(text);
  expect(markedPieces('Everest.', 'lentil')).toEqual([{ text: 'Everest.', hit: false }]);
  expect(markedPieces('Everest.', '')).toEqual([{ text: 'Everest.', hit: false }]);
  expect(markedPieces(null, 'x')).toEqual([{ text: '', hit: false }]);
});

test('the matching messages are counted once each, oldest first, on their stored text', () => {
  expect(matchingIds(thread, 'Lentil')).toEqual([11, 12, 15]);
  expect(matchingIds(thread, 'mountain')).toEqual([13]);
  expect(matchingIds(thread, 'saffron')).toEqual([]);
  expect(matchingIds(thread, '  ')).toEqual([]);
  expect(matchingIds(null, 'x')).toEqual([]);
  // A picture's record is stored text, and found, though the page draws the picture in its place.
  expect(matchingIds([{ id: 1, content: 'what is this\n[Picture: a bowl of chili]', images: [{}] }], 'chili')).toEqual([1]);
});

test('the search opens at the newest match and steps towards the older ones, stopping at each end', () => {
  const ids = matchingIds(thread, 'lentil');
  expect(matchAt(ids, 0)).toBe(15);
  expect(placeLabel(0, ids.length)).toBe('1 of 3');
  let place = stepPlace(0, ids.length, 'older');
  expect([place, matchAt(ids, place), placeLabel(place, ids.length)]).toEqual([1, 12, '2 of 3']);
  place = stepPlace(place, ids.length, 'older');
  expect([place, matchAt(ids, place)]).toEqual([2, 11]);
  expect(stepPlace(place, ids.length, 'older')).toBe(2);
  expect(stepPlace(0, ids.length, 'newer')).toBe(0);
  expect(stepPlace(2, ids.length, 'newer')).toBe(1);
  expect(matchAt([], 0)).toBeNull();
  expect(placeLabel(0, 0)).toBe('');
  expect(clampPlace(9, 3)).toBe(2);
  expect(clampPlace(-4, 3)).toBe(0);
  expect(clampPlace(undefined, 3)).toBe(0);
  expect(clampPlace(1, 0)).toBe(0);
});

test('the list says in how many messages the text was found, and nothing for a title alone', () => {
  expect(foundInLabel(7)).toBe('found in 7');
  expect(foundInLabel(1)).toBe('found in 1');
  expect(foundInLabel(0)).toBe('');
  expect(foundInLabel(null)).toBe('');
  expect(foundInLabel(undefined)).toBe('');
});

test('the conversation on screen leads the results under its own heading', () => {
  const a = { session_id: 'a' }; const b = { session_id: 'b' }; const c = { session_id: 'c' };
  expect(resultGroups([a, b, c], 'b')).toEqual({ 'Current thread': [b], Results: [a, c] });
  expect(Object.keys(resultGroups([a, b, c], 'b'))).toEqual(['Current thread', 'Results']);
  expect(resultGroups([a, b, c], 'zz')).toEqual({ Results: [a, b, c] });
  expect(resultGroups([a, b, c], null)).toEqual({ Results: [a, b, c] });
  expect(resultGroups([b], 'b')).toEqual({ 'Current thread': [b] });
  expect(resultGroups(undefined, 'b')).toEqual({ Results: [] });
});

test('a match is put in the middle of what is seen, and a tall one is shown from its top', () => {
  // A word 2000 px down the thread, in a box 600 px tall that starts 100 px down the screen.
  expect(scrollTopToShow({ boxTop: 100, boxHeight: 600, scrollTop: 0, targetTop: 2100, targetHeight: 20 })).toBe(1710);
  // The same word once the box is already scrolled: the answer does not move.
  expect(scrollTopToShow({ boxTop: 100, boxHeight: 600, scrollTop: 1500, targetTop: 600, targetHeight: 20 })).toBe(1710);
  // A message taller than the box starts just under its top edge.
  expect(scrollTopToShow({ boxTop: 100, boxHeight: 600, scrollTop: 0, targetTop: 2100, targetHeight: 900 })).toBe(1988);
  // Near the start of the thread there is nothing above to scroll to.
  expect(scrollTopToShow({ boxTop: 100, boxHeight: 600, scrollTop: 0, targetTop: 130, targetHeight: 20 })).toBe(0);
});
