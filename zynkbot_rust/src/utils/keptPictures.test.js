import { withKeptPictures } from './keptPictures';

const pic = (name) => ({ base64: name, mimeType: 'image/jpeg' });
const thread = () => [
  { id: 11, role: 'user', content: 'What is this plant?\n[Picture: a fern]' },
  { id: 12, role: 'assistant', content: 'A fern.' },
  { id: 13, role: 'user', content: 'Thanks' },
  { id: 14, role: 'assistant', content: 'Any time.' },
];

test('kept pictures go back under the message with the same stored id', () => {
  const out = withKeptPictures(thread(), [{ message_id: 11, images: [pic('a'), pic('b')] }]);
  expect(out[0].images).toEqual([pic('a'), pic('b')]);
  expect(out[2].images).toBeUndefined();
  expect(out[1]).toEqual({ id: 12, role: 'assistant', content: 'A fern.' });
});

test('nothing kept, or nothing that matches, gives the same array back', () => {
  const t = thread();
  expect(withKeptPictures(t, [])).toBe(t);
  expect(withKeptPictures(t, null)).toBe(t);
  expect(withKeptPictures(t, [{ message_id: 99, images: [pic('a')] }])).toBe(t);
  expect(withKeptPictures(t, [{ message_id: 11, images: [] }])).toBe(t);
  expect(withKeptPictures(t, [null, { message_id: 11 }])).toBe(t);
});

test('a message that still holds its own pictures keeps them, and a reply never gets one', () => {
  const t = thread();
  t[0].images = [pic('mine')];
  const out = withKeptPictures(t, [{ message_id: 11, images: [pic('kept')] }, { message_id: 12, images: [pic('wrong')] }]);
  expect(out).toBe(t);
  expect(out[0].images).toEqual([pic('mine')]);
  expect(out[1].images).toBeUndefined();
});

test('a message just sent has an id of its own and is left alone', () => {
  const t = [...thread(), { id: 1765300000000, role: 'user', content: 'And this?', images: [pic('new')] }];
  const out = withKeptPictures(t, [{ message_id: 11, images: [pic('a')] }]);
  expect(out[0].images).toEqual([pic('a')]);
  expect(out[4].images).toEqual([pic('new')]);
});
