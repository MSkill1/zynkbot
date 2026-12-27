import { MEAL_PREP_ASK, prepWords, prepFor, prepAsked, markPrepAsked } from './mealPrep';
import { asksWhatToMake, wantsSomethingElse } from './dinnerAsk';
import { sameDish, usedAsked, markUsedAsked } from './kitchenUsed';

const chili = { id: 7, words: 'the chili | Big-Batch Beef Chili | Makes about 10 portions.', day: '2026-12-18' };
const soup = { id: 8, words: "let's do the second one | Chicken tortilla soup (large batch)", day: '2026-12-17' };

test('the words of a picked dish that can name it', () => {
  expect(prepWords(chili.words)).toEqual(['chili', 'beef', 'chili']);
  expect(prepWords(soup.words)).toEqual(['chicken', 'tortilla', 'soup']);
  expect(prepWords("let's do the first one | Here is the recipe for a large batch:")).toEqual([]);
});

test('a dish made is the picked dish by the word the person picked it with, or when all of its name is in the recipe\'s', () => {
  expect(prepFor('Beef chili', [chili, soup])).toBe(chili);
  expect(prepFor('Chili', [soup, chili])).toBe(chili);
  expect(prepFor('tortilla soup', [chili, soup])).toBe(soup);
  expect(prepFor('Chicken soup', [chili, soup])).toBe(soup);
  expect(prepFor('Scrambled eggs', [chili, soup])).toBeNull();
  // They said "the chili": a chili under another name is still it.
  expect(prepFor('Brisket chili', [chili])).toBe(chili);
  // A word shared with the recipe's name alone is not enough: other dinners of that week.
  expect(prepFor('Beef tacos', [chili, soup])).toBeNull();
  expect(prepFor('Chicken thighs', [chili, soup])).toBeNull();
  expect(prepFor('Beef and broccoli', [chili])).toBeNull();
  // "The second one" names nothing, so the recipe's name decides.
  expect(prepFor('Soup', [soup])).toBe(soup);
  // A word that names no dish joins nothing: "Big salad" is not the big batch.
  expect(prepFor('Big salad', [chili])).toBeNull();
  expect(prepFor('Dinner', [chili])).toBeNull();
  expect(prepFor('Chili', [])).toBeNull();
  expect(prepFor('', [chili])).toBeNull();
});

test('"None" for a dish is remembered, and a dish made again on a later day is asked about again', () => {
  localStorage.clear();
  expect(prepAsked(3, '2026-12-18')).toBe(false);
  markPrepAsked(3, '2026-12-18');
  expect(prepAsked(3, '2026-12-18')).toBe(true);
  expect(prepAsked(3, '2026-12-27')).toBe(false);
  expect(prepAsked(4, '2026-12-18')).toBe(false);
});

test('the button\'s sentence is no question about tonight\'s dinner', () => {
  // No "Something else" button under its reply, and the app does not hand out its kept dinners for it.
  expect(asksWhatToMake(MEAL_PREP_ASK)).toBe(false);
  expect(wantsSomethingElse(MEAL_PREP_ASK)).toBe(false);
});

test('portions frozen from the window are the dish itself, by its words', () => {
  localStorage.clear();
  expect(sameDish('Beef chili', 'beef chilis')).toBe(true);
  // What stands in brackets is not part of a name.
  expect(sameDish('Beef chili', 'Beef chili (large batch)')).toBe(true);
  expect(sameDish('Beef chili', 'Beef chili soup')).toBe(false);
  expect(sameDish('Brisket chili', 'brisket')).toBe(false);
  expect(sameDish('', '')).toBe(false);
});

test('what a making used up is answered for that making, not for the dish for good', () => {
  localStorage.clear();
  expect(usedAsked(500, '2026-12-17', 'Brisket')).toBe(false);
  markUsedAsked(500, '2026-12-17', 'Brisket');
  expect(usedAsked(500, '2026-12-17', 'brisket ')).toBe(true);
  // The same dish made again on another day, and another dish: not answered yet.
  expect(usedAsked(500, '2026-12-30', 'brisket')).toBe(false);
  expect(usedAsked(501, '2026-12-17', 'brisket')).toBe(false);
});
