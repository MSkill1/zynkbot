import { picturesToCarry } from './picturesToCarry';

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
