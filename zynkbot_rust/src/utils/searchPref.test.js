import { searchAsksFirst, setSearchAsksFirst, onSearchPrefChange } from './searchPref';

beforeEach(() => localStorage.clear());

test('a new install shows the search first, and the choice is kept and announced', () => {
  expect(searchAsksFirst()).toBe(true);
  const heard = jest.fn();
  const stop = onSearchPrefChange(heard);
  setSearchAsksFirst(false);
  expect(searchAsksFirst()).toBe(false);
  expect(heard).toHaveBeenCalledTimes(1);
  setSearchAsksFirst(true);
  expect(searchAsksFirst()).toBe(true);
  stop();
  setSearchAsksFirst(false);
  expect(heard).toHaveBeenCalledTimes(2);
});
