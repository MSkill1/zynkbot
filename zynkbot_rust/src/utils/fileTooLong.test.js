import { tooLongNotice, roomTokens, textBlockOf } from './fileTooLong';

const file = (chars, name = 'notes.txt') => ({ name, content: 'x'.repeat(chars), isImage: false });

test('a file that fits says nothing', () => {
  expect(tooLongNotice([file(1000)], 8192, 'Sophro')).toBeNull();
});

test('no text file attached says nothing, whatever the pictures weigh', () => {
  expect(tooLongNotice([], 8192, 'Sophro')).toBeNull();
  expect(tooLongNotice([{ name: 'a.jpg', isImage: true, base64: 'x'.repeat(900000) }], 4096, 'Sophro')).toBeNull();
});

test('the room is the window less a quarter, and never less than 2,000 tokens for the rest', () => {
  expect(roomTokens(200000)).toBe(150000);
  expect(roomTokens(8192)).toBe(6144);   // a quarter of it, 2,048, is the larger share
  expect(roomTokens(4096)).toBe(2096);
});

test('a file past the room is refused in words, naming the model and where to put it', () => {
  // 4,096-token window: 2,096 tokens of room, about 8,384 characters. 60,000 characters do not fit.
  const text = tooLongNotice([file(60000)], 4096, 'Sophro-4B.gguf');
  expect(text).toMatch(/^This file is too long to send: about 10,000 words, and Sophro-4B can read about 1,400 in one message/);
  expect(text).toMatch(/Nothing was sent\. Your message and the file are still here\./);
  expect(text).toMatch(/Knowledge Base/);
  expect(text).not.toMatch(/Send anyway/i);
  expect(text).not.toMatch(/token/i);
});

test('the edge: the last size that fits, and the first that does not', () => {
  const room = roomTokens(8192);                       // 6,192 tokens, 24,768 characters of block
  const wrapper = textBlockOf([file(0)]).length;       // what the block adds around the text
  expect(tooLongNotice([file(room * 4 - wrapper)], 8192, 'm')).toBeNull();
  expect(tooLongNotice([file(room * 4 - wrapper + 1)], 8192, 'm')).not.toBeNull();
});

test('several files are counted together and spoken of in the plural', () => {
  const text = tooLongNotice([file(20000, 'a.txt'), file(20000, 'b.txt'), { name: 'p.png', isImage: true }], 8192, '');
  expect(text).toMatch(/^These files are too long to send/);
  expect(text).toMatch(/this model can read/);
  expect(text).toMatch(/the files are still here/);
});
