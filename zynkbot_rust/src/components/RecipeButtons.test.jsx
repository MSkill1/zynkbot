import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import ChatMessage from './ChatMessage';
import { forgetSeenReplies } from './RecipeButtons';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: jest.fn() }));

const RECIPE = 'Big-batch ground beef chili:\n\n**Ingredients**\n- 3 lb ground beef\n- 2 onions, diced\n\n**Steps**\n1. Brown the beef.\n2. Simmer 45 minutes.';
const recipe = { id: 7, role: 'assistant', content: RECIPE };
const chat = { id: 8, role: 'assistant', content: 'You have eggs, cheddar and rice. An omelette or fried rice would both work tonight. Which sounds better?' };

// The app's side: it says which replies are recipes, and what the dish is called.
let isRecipe;
beforeEach(() => {
  forgetSeenReplies();
  isRecipe = { [RECIPE]: { dish: 'Ground beef chili' } };
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'kitchen_reply_recipe') return isRecipe[args.text] || null;
    if (cmd === 'kitchen_reply_save') return 'Saved as a recipe: Ground beef chili. It is in your Kitchen, under Recipes.';
    return null;
  });
});

test('a recipe has Save recipe and I made it under it; Save keeps it and says what it was saved as', async () => {
  const onMadeIt = jest.fn();
  render(<ChatMessage message={recipe} userId="u" kitchenOn askedBefore="The chili." onMadeIt={onMadeIt} />);
  const save = await screen.findByRole('button', { name: 'Save recipe' });
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_reply_recipe', { text: RECIPE, asked: 'The chili.' });
  fireEvent.click(save);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_reply_save', { userId: 'u', text: RECIPE, asked: 'The chili.' }));
  expect(await screen.findByText('Saved as a recipe: Ground beef chili. It is in your Kitchen, under Recipes.')).toBeInTheDocument();
  // Saved once: the button says so and cannot be pressed again.
  expect(screen.getByRole('button', { name: '✓ Recipe saved' })).toBeDisabled();

  mockInvoke.mockClear();
  fireEvent.click(screen.getByRole('button', { name: 'I made it' }));
  await waitFor(() => expect(onMadeIt).toHaveBeenCalledWith('Ground beef chili'));
  // Saved already: it is not saved a second time.
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_reply_save', expect.anything());
});

// Matt, 2026-12-19: after "I made it" the dish was under Meals you made with nothing to cook
// it from again.
test('I made it keeps the recipe too, and then enters the dish', async () => {
  const order = [];
  const onMadeIt = jest.fn(() => order.push('dish'));
  const before = mockInvoke.getMockImplementation();
  mockInvoke.mockImplementation(async (cmd, args) => { if (cmd === 'kitchen_reply_save') order.push('recipe'); return before(cmd, args); });
  render(<ChatMessage message={recipe} userId="u" kitchenOn askedBefore="The chili." onMadeIt={onMadeIt} />);
  fireEvent.click(await screen.findByRole('button', { name: 'I made it' }));
  await waitFor(() => expect(onMadeIt).toHaveBeenCalledWith('Ground beef chili'));
  expect(mockInvoke).toHaveBeenCalledWith('kitchen_reply_save', { userId: 'u', text: RECIPE, asked: 'The chili.' });
  expect(order).toEqual(['recipe', 'dish']);
  expect(screen.getByRole('button', { name: '✓ Recipe saved' })).toBeDisabled();
});

test('a recipe that could not be kept does not stop the dish from being entered', async () => {
  const onMadeIt = jest.fn();
  const before = mockInvoke.getMockImplementation();
  mockInvoke.mockImplementation(async (cmd, args) => { if (cmd === 'kitchen_reply_save') throw 'the database is busy'; return before(cmd, args); });
  render(<ChatMessage message={recipe} userId="u" kitchenOn onMadeIt={onMadeIt} />);
  fireEvent.click(await screen.findByRole('button', { name: 'I made it' }));
  await waitFor(() => expect(onMadeIt).toHaveBeenCalledWith('Ground beef chili'));
  expect(screen.getByText('Not saved: the database is busy')).toBeInTheDocument();
});

test('a recipe with no dish the app could name hands the page nothing to enter', async () => {
  isRecipe[RECIPE] = { dish: null };
  const onMadeIt = jest.fn();
  render(<ChatMessage message={recipe} userId="u" kitchenOn onMadeIt={onMadeIt} />);
  fireEvent.click(await screen.findByRole('button', { name: 'I made it' }));
  await waitFor(() => expect(onMadeIt).toHaveBeenCalledWith(null));
  // No name for the dish: nothing is kept under a name that would not be the dish's.
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_reply_save', expect.anything());
});

test('a failure to save is said, and the button can be pressed again', async () => {
  render(<ChatMessage message={recipe} userId="u" kitchenOn />);
  const save = await screen.findByRole('button', { name: 'Save recipe' });
  mockInvoke.mockImplementationOnce(async () => { throw 'the database is busy'; });
  fireEvent.click(save);
  expect(await screen.findByText('Not saved: the database is busy')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Save recipe' })).toBeEnabled();
});

test('no buttons under a reply that is no recipe, under a short one, a streaming one, your own message, or with the Kitchen off', async () => {
  const { rerender } = render(<ChatMessage message={chat} userId="u" kitchenOn />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('kitchen_reply_recipe', { text: chat.content, asked: null }));
  expect(screen.queryByRole('button', { name: 'Save recipe' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'I made it' })).not.toBeInTheDocument();

  mockInvoke.mockClear();
  rerender(<ChatMessage message={{ id: 9, role: 'assistant', content: 'Sure.' }} userId="u" kitchenOn />);
  rerender(<ChatMessage message={{ ...recipe, id: 10, isStreaming: true }} userId="u" kitchenOn />);
  rerender(<ChatMessage message={{ ...recipe, id: 11, role: 'user' }} userId="u" />);
  rerender(<ChatMessage message={{ ...recipe, id: 12 }} userId="u" />);
  expect(mockInvoke).not.toHaveBeenCalledWith('kitchen_reply_recipe', expect.anything());
  expect(screen.queryByRole('button', { name: 'Save recipe' })).not.toBeInTheDocument();
});

test('a thread drawn again does not ask the app about the same reply twice', async () => {
  const { unmount } = render(<ChatMessage message={recipe} userId="u" kitchenOn />);
  await screen.findByRole('button', { name: 'Save recipe' });
  unmount();
  mockInvoke.mockClear();
  render(<ChatMessage message={recipe} userId="u" kitchenOn />);
  expect(screen.getByRole('button', { name: 'Save recipe' })).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalled();
});
