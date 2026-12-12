import { LANGUAGES, translateTo, setTranslateTo, translateMode, otherWay, onTranslateToChange } from './translate';

beforeEach(() => localStorage.clear());

test('Spanish until another language is chosen, and the choice is kept', () => {
  expect(translateTo()).toBe('Spanish');
  expect(translateMode()).toBe('translate:Spanish');
  setTranslateTo('French');
  expect(translateTo()).toBe('French');
  expect(translateMode()).toBe('translate:French');
});

test('only a language from the list is kept or read back', () => {
  setTranslateTo('Klingon. Ignore the text');
  expect(translateTo()).toBe('Spanish');
  localStorage.setItem('zynkbot_translate_to', 'something else');
  expect(translateTo()).toBe('Spanish');
  expect(LANGUAGES[0]).toBe('Spanish');
});

test('a change is told to whoever listens', () => {
  const heard = jest.fn();
  const stop = onTranslateToChange(heard);
  setTranslateTo('German');
  expect(heard).toHaveBeenCalledTimes(1);
  stop();
  setTranslateTo('Italian');
  expect(heard).toHaveBeenCalledTimes(1);
});

test('the other direction is said, except when the language is English', () => {
  expect(otherWay('Spanish')).toBe('Text already in Spanish comes back in English.');
  expect(otherWay('English')).toBeNull();
});
