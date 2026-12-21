import { WHAT_CAN_I_MAKE, SOMETHING_ELSE, NO_MORE_DINNERS, asksWhatToMake, wantsSomethingElse, dinnerSuggested, somethingElseOffered } from './dinnerAsk';

const ASKED = WHAT_CAN_I_MAKE;

// The same sentences as the tests in src-tauri/src/dinner_ideas.rs.
test('only the two buttons\' sentences are the request', () => {
  expect(ASKED).toBe('What can I make tonight from what I have?');
  expect(asksWhatToMake(ASKED)).toBe(true);
  expect(asksWhatToMake(' What can I make tonight from what I have? ')).toBe(true);
  for (const m of ['What can I make tonight?', 'what should I cook?', 'What’s for dinner tonight?', 'what can we make with this', 'what can I make tonight from what I have',
    'can I make pancakes?', 'what do I have in the kitchen right now?', 'What can I make of this letter from the bank?', SOMETHING_ELSE, '', null]) expect([m, asksWhatToMake(m)]).toEqual([m, false]);
  expect(wantsSomethingElse(SOMETHING_ELSE)).toBe(true);
  for (const m of ['Something else', 'something different, please', 'What else can I make tonight?', 'Another idea?', 'I want something else to drink', ASKED, '', null]) expect([m, wantsSomethingElse(m)]).toEqual([m, false]);
});

test('the button is offered after a dinner question and after each press, and not otherwise', () => {
  expect(dinnerSuggested([ASKED])).toBe(true);
  expect(dinnerSuggested(['hello', ASKED])).toBe(true);
  expect(dinnerSuggested([ASKED, SOMETHING_ELSE])).toBe(true);
  expect(dinnerSuggested([ASKED, SOMETHING_ELSE, SOMETHING_ELSE, SOMETHING_ELSE])).toBe(true);
  // Not when something else was talked about since, and not for "something else" with no dinner asked for.
  expect(dinnerSuggested([ASKED, 'How long does it take?'])).toBe(false);
  expect(dinnerSuggested([ASKED, "what's the weather", SOMETHING_ELSE])).toBe(false);
  expect(dinnerSuggested([SOMETHING_ELSE])).toBe(false);
  expect(dinnerSuggested(['what should I cook?', SOMETHING_ELSE])).toBe(false);
  expect(dinnerSuggested(['What can I make tonight?'])).toBe(false);
  expect(dinnerSuggested([])).toBe(false);
  expect(dinnerSuggested(undefined)).toBe(false);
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
  expect(somethingElseOffered([u('What can I make with scrap wood?'), a('A birdhouse.')])).toBe(false);
  expect(somethingElseOffered([u('what should I cook?'), a('An omelet.')])).toBe(false);
  expect(somethingElseOffered([])).toBe(false);
});
