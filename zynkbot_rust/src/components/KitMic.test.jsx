import { asItem, withSaid } from './KitMic';

jest.mock('./VoiceButton', () => () => null);

// Matt, 2026-12-09: a mic beside the add box of each kit's window, "so you can dictate
// Applebee's fish and chips".
test('dictated words become an item: no full stop, and they follow what is already in the box', () => {
  expect(asItem("Applebee's fish and chips.")).toBe("Applebee's fish and chips");
  expect(asItem('  two eggs  ')).toBe('two eggs');
  expect(asItem('Milk!')).toBe('Milk');
  expect(asItem('')).toBe('');
  expect(asItem(null)).toBe('');
  expect(withSaid('', 'milk')).toBe('milk');
  expect(withSaid('2', 'eggs')).toBe('2 eggs');
  expect(withSaid('2 ', 'eggs')).toBe('2 eggs');
  expect(withSaid(undefined, 'eggs')).toBe('eggs');
});
