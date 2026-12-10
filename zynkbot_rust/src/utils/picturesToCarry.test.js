import { picturesToCarry, speaksOfAPicture } from './picturesToCarry';

const u = (n) => ({ role: 'user', images: Array.from({ length: n }, (_, i) => ({ base64: `p${i}` })) });
const a = () => ({ role: 'assistant' });
const t = () => ({ role: 'user' });

test('a turn with four pictures travels whole (KI-130), and earlier turns while three fit', () => {
  expect([...picturesToCarry([u(4), a(), t()], false)]).toEqual([0]);
  expect([...picturesToCarry([u(1), a(), u(1), a(), u(1), a(), u(1), a()], false)].sort()).toEqual([2, 4, 6]);
  expect([...picturesToCarry([u(2), a(), u(2), a()], false)]).toEqual([2]);
  expect([...picturesToCarry([u(1), a(), u(2), a()], false)].sort()).toEqual([0, 2]);
});

test('after two picture-less turns nothing travels, unless the new message brings a picture', () => {
  const thread = [u(1), a(), t(), a(), t(), a(), t(), a()];
  expect(picturesToCarry(thread, false).size).toBe(0);
  expect([...picturesToCarry(thread, true)]).toEqual([0]);
  expect([...picturesToCarry([u(1), a(), t(), a(), t(), a()], false)]).toEqual([0]);
});

test('a picture that failed to send does not travel', () => {
  expect(picturesToCarry([{ ...u(1), sendFailed: true }, a()], false).size).toBe(0);
});

test('a message that speaks of a picture sends the newest ones again, however far back', () => {
  const thread = [u(1), a(), u(2), a(), t(), a(), t(), a(), t(), a()];
  expect(picturesToCarry(thread, false).size).toBe(0);
  expect([...picturesToCarry(thread, false, true)].sort()).toEqual([0, 2]);
  // Nothing to send in a thread that never had one.
  expect(picturesToCarry([t(), a(), t(), a()], false, true).size).toBe(0);
});

test('which messages speak of a picture', () => {
  for (const m of ['Look at that photo again', 'what does the screenshot say?', 'In the second picture, what brand is it?',
    'Compare the two images', 'the pic I sent earlier', 'Those PHOTOS from before', 'the photograph', 'that snapshot']) {
    expect(speaksOfAPicture(m)).toBe(true);
  }
  for (const m of ['What is the capital of France?', 'Remind me to water the ferns', 'It was a picturesque town', 'an epic story',
    'imagine that', 'my topics for today', '', null, undefined]) {
    expect(speaksOfAPicture(m)).toBe(false);
  }
});
