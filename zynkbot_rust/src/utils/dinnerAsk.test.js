import { SOMETHING_ELSE, NO_MORE_DINNERS, asksWhatToMake, wantsSomethingElse, dinnerSuggested, somethingElseOffered } from './dinnerAsk';

const ASKED = 'What can I make tonight from what I have?';

// The same sentences as the tests in src-tauri/src/dinner_ideas.rs.
test('asking what to make is told from other kitchen talk', () => {
  for (const m of [ASKED, 'what should I cook?', 'What’s for dinner tonight?', 'what can we make with this', 'any idea what to make']) expect([m, asksWhatToMake(m)]).toEqual([m, true]);
  for (const m of ['what do I have in the kitchen right now?', 'can I make pancakes?', "I'm making chili tonight", "we're out of eggs", SOMETHING_ELSE]) expect([m, asksWhatToMake(m)]).toEqual([m, false]);
});

test('the words that ask for a different dinner', () => {
  for (const m of [SOMETHING_ELSE, 'Something else', 'something different, please', 'What else can I make tonight?', 'Another idea?', 'A different dinner']) expect([m, wantsSomethingElse(m)]).toEqual([m, true]);
  for (const m of ['Anything else I need for it?', 'How long does it take?', 'that was too salty', 'I want something else to drink', '', null]) expect([m, wantsSomethingElse(m)]).toEqual([m, false]);
});

test('the button is offered after a dinner question and after each press, and not otherwise', () => {
  expect(dinnerSuggested([ASKED])).toBe(true);
  expect(dinnerSuggested(['hello', ASKED])).toBe(true);
  expect(dinnerSuggested([ASKED, SOMETHING_ELSE])).toBe(true);
  expect(dinnerSuggested([ASKED, SOMETHING_ELSE, SOMETHING_ELSE, 'something different'])).toBe(true);
  // Not when something else was talked about since, and not for "something else" with no dinner asked for.
  expect(dinnerSuggested([ASKED, 'How long does it take?'])).toBe(false);
  expect(dinnerSuggested([ASKED, "what's the weather", SOMETHING_ELSE])).toBe(false);
  expect(dinnerSuggested([SOMETHING_ELSE])).toBe(false);
  expect(dinnerSuggested(['add marinara to my kitchen', 'Something else'])).toBe(false);
  expect(dinnerSuggested([])).toBe(false);
  expect(dinnerSuggested(undefined)).toBe(false);
});

test('the button sends a message that is itself a request for something else', () => {
  expect(wantsSomethingElse(SOMETHING_ELSE)).toBe(true);
  expect(SOMETHING_ELSE).toMatch(/tonight/); // the Kitchen kit's word: the message reaches the kit by itself
});

test('under the newest reply only: a finished dinner suggestion, not a failure and not "no other ideas"', () => {
  const u = (content) => ({ role: 'user', content });
  const a = (content, more = {}) => ({ role: 'assistant', content, ...more });
  expect(somethingElseOffered([u(ASKED), a('You can make chili.')])).toBe(true);
  expect(somethingElseOffered([u(ASKED), a('You can make chili.'), u(SOMETHING_ELSE), a('Taco salad: cook the beef.')])).toBe(true);
  expect(somethingElseOffered([u(ASKED), a('You can make', { isStreaming: true })])).toBe(false);
  expect(somethingElseOffered([u(ASKED)])).toBe(false);
  expect(somethingElseOffered([u(ASKED), a('Error: no connection. Please check your connection and try again.')])).toBe(false);
  expect(somethingElseOffered([u(ASKED), a('You can make chili.'), u(SOMETHING_ELSE), a(NO_MORE_DINNERS)])).toBe(false);
  expect(somethingElseOffered([u('hello'), a('Hi.')])).toBe(false);
  expect(somethingElseOffered([])).toBe(false);
});
