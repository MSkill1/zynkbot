import { weekPlanOn } from './weekPlan';

// "Something else" after a dinner suggestion (Matt, 2026-12-17: "make it a button that says something else",
// in the conversation and in the Kitchen window alike). Tester Mike, on beta 2, got the same dinner each
// time he asked: the model on the phone answers the same question with the same words.
//
// The word lists are the same as in src-tauri/src/dinner_ideas.rs (asks_what_to_make, wants_something_else):
// there the app asks the model for a list of dinners and hands them out one by one, here the page decides
// whether the button is shown. A phrase
// added on one side is added on the other; the two test files try the same sentences.

// What the app says when it has no dinner left to offer (dinner_ideas.rs, NO_MORE): no button under it.
export const NO_MORE_DINNERS = 'I have no other dinner ideas from what is in your kitchen right now. Tell me what you feel like eating and I will work from that.';

// What the button sends. "tonight" makes it the Kitchen kit's message by its own words.
export const SOMETHING_ELSE = 'Something else for tonight, please.';

// What the app writes under a week of suggested dinners (meals.rs, suggested_note): the reply
// that ends with it gets a button that opens the Kitchen at This week (Matt, 2026-12-18).
export const DINNERS_TO_CHOOSE = 'Open the Kitchen to keep the dinners you want.';
// Only while the week of dinners is on (utils/weekPlan.js): set aside, the Kitchen has no This
// week to open, and a reply of an older day that ends with the sentence gets no button.
export const dinnersToChoose = (message) => weekPlanOn() && !!message && message.role === 'assistant' && String(message.content || '').includes(DINNERS_TO_CHOOSE);

const plain = (s) => String(s || '').trim().toLowerCase().replace(/[‘’]/g, "'");

const ASKS = [
  'what can i make', 'what could i make', 'what should i make', 'what can we make', 'what could we make', 'what should we make',
  'what can i cook', 'what could i cook', 'what should i cook', 'what can we cook', 'what could we cook', 'what should we cook',
  'what to make', 'what to cook', "what's for dinner", 'what is for dinner', "what's for supper", 'what is for supper',
];
const ELSE_STARTS = ['something else', 'something different', 'another idea', 'another dinner', 'another dish', 'a different dinner', 'a different dish'];
const ELSE_HOLDS = ['what else can i make', 'what else could i make', 'what else can we make', 'what else can i cook', 'what else could i cook', 'what else can we cook'];

// "What can I make tonight from what I have?" and its spoken relatives.
export function asksWhatToMake(message) {
  const m = plain(message);
  return ASKS.some((p) => m.includes(p));
}

// "Something else", typed or sent by the button.
export function wantsSomethingElse(message) {
  const m = plain(message);
  return ELSE_STARTS.some((p) => m.startsWith(p)) || ELSE_HOLDS.some((p) => m.includes(p));
}

// Whether the newest reply is a dinner suggestion. `said`: the person's messages, oldest first, the
// newest last. True when the newest asks what to make, or asks for something else after such a
// question (however many times in a row).
export function dinnerSuggested(said) {
  const list = Array.isArray(said) ? said : [];
  let i = list.length - 1;
  if (i < 0) return false;
  if (asksWhatToMake(list[i])) return true;
  if (!wantsSomethingElse(list[i])) return false;
  while (i >= 0 && wantsSomethingElse(list[i]) && !asksWhatToMake(list[i])) i -= 1;
  return i >= 0 && asksWhatToMake(list[i]);
}

// Is "Something else" offered under the newest message? `messages`: the conversation as the page holds
// it. Yes when the newest message is a finished reply to a dinner question (or to an earlier request for
// something else), and not the app's "no other ideas" or a failed reply.
export function somethingElseOffered(messages) {
  const list = Array.isArray(messages) ? messages : [];
  const last = list[list.length - 1];
  if (!last || last.role !== 'assistant' || last.isStreaming) return false;
  const text = String(last.content || '').trim();
  if (!text || text.startsWith('Error:') || text === NO_MORE_DINNERS) return false;
  return dinnerSuggested(list.filter((m) => m.role === 'user').map((m) => m.content));
}
