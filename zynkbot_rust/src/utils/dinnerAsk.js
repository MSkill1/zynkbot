import { weekPlanOn } from './weekPlan';

// "Something else" after a dinner suggestion (Matt, 2026-12-17: "make it a button that says something else",
// in the conversation and in the Kitchen window alike). Tester Mike, on beta 2, got the same dinner each
// time he asked: the model on the phone answers the same question with the same words.
//
// Since 2026-12-20 the Kitchen window's "What can I make tonight?" button sends a request of its own, and
// only its sentence does (Matt: "when someone wants to have the model suggest what it can make, you have
// to open the app and tap the button"). The app knows the two buttons' sentences word for word
// (src-tauri/src/dinner_ideas.rs, ASK_MESSAGE and ELSE_MESSAGE); here the page decides by the same two
// sentences whether "Something else" is shown. The question in other words is an ordinary message.

// What the app says when it has no dinner left to offer (dinner_ideas.rs, NO_MORE): no button under it.
export const NO_MORE_DINNERS = 'I have no other dinner ideas from what is in your kitchen right now. Tell me what you feel like eating and I will work from that.';

// What the Kitchen window's "What can I make tonight?" button sends: the sentence of the Kitchen kit's own
// prompt (kits/kitchen.json), which KitchenModal.jsx reads from the kit.
export const WHAT_CAN_I_MAKE = 'What can I make tonight from what I have?';

// What the "Something else" button sends.
export const SOMETHING_ELSE = 'Something else for tonight, please.';

// What the app writes under a week of suggested dinners (meals.rs, suggested_note): the reply
// that ends with it gets a button that opens the Kitchen at This week (Matt, 2026-12-18).
export const DINNERS_TO_CHOOSE = 'Open the Kitchen to keep the dinners you want.';
// Only while the week of dinners is on (utils/weekPlan.js): set aside, the Kitchen has no This
// week to open, and a reply of an older day that ends with the sentence gets no button.
export const dinnersToChoose = (message) => weekPlanOn() && !!message && message.role === 'assistant' && String(message.content || '').includes(DINNERS_TO_CHOOSE);

// The sentence of the Kitchen window's button, and no other wording.
export function asksWhatToMake(message) {
  return String(message || '').trim() === WHAT_CAN_I_MAKE;
}

// The sentence of the "Something else" button.
export function wantsSomethingElse(message) {
  return String(message || '').trim() === SOMETHING_ELSE;
}

// Whether the newest reply is a dinner suggestion. `said`: the person's messages, oldest first, the
// newest last. True when the newest is the Kitchen button's question, or "Something else" after it
// (however many times in a row).
export function dinnerSuggested(said) {
  const list = Array.isArray(said) ? said : [];
  let i = list.length - 1;
  if (i < 0) return false;
  if (asksWhatToMake(list[i])) return true;
  if (!wantsSomethingElse(list[i])) return false;
  while (i >= 0 && wantsSomethingElse(list[i])) i -= 1;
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
