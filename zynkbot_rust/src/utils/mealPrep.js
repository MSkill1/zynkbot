// Meal prep (Matt, 2026-12-18): "a way for you to look at what was in your kitchen and then
// do meal prep, where you cook a large amount of chili, freeze most of it." The Kitchen
// window's Meal prep button sends MEAL_PREP_ASK; Zynkbot suggests two or three dishes for a
// large batch, the person says which, and its recipe comes back (src-tauri/src/prep.rs).
// The app keeps which dish was picked. When a dish entered under Meals you made is that
// dish (prepFor), the window asks how many portions went in the freezer.

import { nameWords } from './kitchenUsed';

// What the button sends. The same sentence as ASK in src-tauri/src/prep.rs.
export const MEAL_PREP_ASK = 'Help me meal prep from what I have.';

// Words of a choice or of a recipe's opening that name no dish: "let's do the second one",
// "Here is the recipe for a large batch", "Makes about 10 portions". In the form nameWords
// gives them (plurals as one).
const NOT_A_DISH = new Set(['big', 'batch', 'large', 'larger', 'huge', 'recipe', 'here', 'there', 'great', 'good', 'nice', 'choice', 'make', 'making', 'made',
  'portion', 'serving', 'serve', 'about', 'around', 'this', 'that', 'one', 'first', 'second', 'third', 'last', 'middle', 'option', 'number', 'let', 'do', 'go',
  'want', 'like', 'would', 'please', 'ok', 'okay', 'sure', 'sound', 'yes', 'yeah', 'it', 'is', 'are', 'your', 'you', 'we', 'me', 'us', 'cook', 'cooking', 'will',
  'can', 'could', 'to', 'think', 'how', 'pick', 'choose', 'take', 'try', 'easy', 'simple', 'classic', 'hearty', 'homemade', 'freezer', 'friendly', 'freeze',
  'dish', 'meal', 'prep', 'dinner', 'best', 'idea', 'all', 'right', 'then', 'some', 'something', 'thing', 'ingredient', 'instruction', 'step', 'need', 'what',
  'have', 'has', 'kitchen', 'missing', 'buy', 'yield', 'time', 'minute', 'hour', 'total', 'enough', 'plenty', 'well', 'so', 'now', 'just', 'rather', 'maybe']);

/** The words that can name the dish, of what was kept about a picked one. */
export const prepWords = (words) => nameWords(words).filter((w) => !NOT_A_DISH.has(w));

/**
 * Of the picked dishes (`pending`, each { id, words, day }, newest first), the one this dish
 * is. `words` holds what the person said when picking, then the recipe's opening lines, with
 * " | " between ("the chili | Big-Batch Beef Chili"). The dish is the picked one when
 *   - it shares a naming word with what the person said: they said "the chili", and "Brisket
 *     chili" is it, whatever the recipe was called; or
 *   - every naming word of the dish is among the picked dish's words: "Tortilla soup" is
 *     "let's do the second one | Chicken tortilla soup".
 * A dish that only shares a word with the recipe's name is not: "Beef tacos" is not the
 * "Big-Batch Beef Chili", and "Chicken thighs" is not the chicken soup. Until 2026-12-18 any
 * shared word counted, and since the question is asked of every making, an evening of beef
 * tacos would have been asked how many portions went in the freezer. Null when none fits.
 */
export function prepFor(dish, pending) {
  const made = [...new Set(nameWords(dish).filter((w) => !NOT_A_DISH.has(w)))];
  if (made.length === 0) return null;
  return (pending || []).find((p) => {
    const all = new Set(prepWords(p.words));
    const said = new Set(prepWords(String(p.words || '').split('|')[0]));
    return made.some((w) => said.has(w)) || made.every((w) => all.has(w));
  }) || null;
}

// "None" for a dish: it is not asked about again. Kept on the device, by the dish's row.
const ASKED_KEY = 'zynkbot_kitchen_prep_asked';
const read = () => { try { const v = JSON.parse(localStorage.getItem(ASKED_KEY) || '[]'); return Array.isArray(v) ? v : []; } catch (_) { return []; } };
export const prepAsked = (mealId, made) => read().includes(`${mealId}:${made || ''}`);
export const markPrepAsked = (mealId, made) => {
  try { localStorage.setItem(ASKED_KEY, JSON.stringify([...read(), `${mealId}:${made || ''}`].slice(-100))); } catch (_) { }
};
