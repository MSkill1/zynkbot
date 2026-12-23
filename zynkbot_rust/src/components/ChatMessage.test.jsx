import React from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import ChatMessage from './ChatMessage';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: jest.fn() }));

const reply = { role: 'assistant', content: '## Outreach plan\n\n1. Discord\n2. Show HN' };

test('Save under a reply keeps it as a document and says where it went', async () => {
  mockInvoke.mockResolvedValue({ name: 'Outreach plan.md', path: '/home/u/Documents/Zynkbot/Outreach plan.md', on_phone: false });
  render(<ChatMessage message={reply} />);
  fireEvent.click(screen.getByLabelText('Save this reply as a document'));
  expect(mockInvoke).toHaveBeenCalledWith('save_reply_document', { text: reply.content, title: null });
  expect(await screen.findByRole('status')).toHaveTextContent('Saved as /home/u/Documents/Zynkbot/Outreach plan.md');
});

test('on a phone the line names the Zynkbot folder, and a failure is said', async () => {
  mockInvoke.mockResolvedValueOnce({ name: 'Outreach plan.md', path: '/data/x/ZynkbotShare/Outreach plan.md', on_phone: true });
  render(<ChatMessage message={reply} />);
  fireEvent.click(screen.getByLabelText('Save this reply as a document'));
  expect(await screen.findByRole('status')).toHaveTextContent('Saved as Outreach plan.md in the Zynkbot folder');
  mockInvoke.mockRejectedValueOnce('Could not write the file');
  fireEvent.click(screen.getByLabelText('Save this reply as a document'));
  expect(await screen.findByText('Not saved: Could not write the file')).toBeInTheDocument();
});

test('a message of your own has no Save', () => {
  render(<ChatMessage message={{ role: 'user', content: 'make me a list' }} />);
  expect(screen.queryByLabelText('Save this reply as a document')).not.toBeInTheDocument();
});

test('the buttons under a message are symbols with their words as names, and no words on the page', () => {
  const onRegenerate = jest.fn();
  render(<ChatMessage message={reply} onRegenerate={onRegenerate} onReport={() => {}} onSpeak={() => {}} />);
  for (const name of ['Copy message', 'Save this reply as a document', 'Regenerate last response', 'Report a problem with this reply', 'Read this reply aloud']) {
    expect(screen.getByLabelText(name)).toBeInTheDocument();
  }
  for (const word of ['Copy', 'Save', 'Regenerate', 'Report', 'Read aloud']) expect(screen.queryByText(word)).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Regenerate last response'));
  expect(onRegenerate).toHaveBeenCalledTimes(1);
});

test('holding a button on a phone shows its word and does not press it', () => {
  jest.useFakeTimers();
  const onRegenerate = jest.fn();
  render(<ChatMessage message={reply} onRegenerate={onRegenerate} />);
  const b = screen.getByLabelText('Regenerate last response');
  fireEvent.touchStart(b);
  act(() => { jest.advanceTimersByTime(500); });
  expect(screen.getByRole('tooltip')).toHaveTextContent('Regenerate');
  fireEvent.touchEnd(b);
  fireEvent.click(b);
  expect(onRegenerate).not.toHaveBeenCalled();
  act(() => { jest.advanceTimersByTime(2000); });
  expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
  fireEvent.click(b);
  expect(onRegenerate).toHaveBeenCalledTimes(1);
  jest.useRealTimers();
});

test('while a reply is read aloud its Stop keeps the word', () => {
  render(<ChatMessage message={reply} onSpeak={() => {}} isSpeaking />);
  expect(screen.getByLabelText('Stop reading')).toHaveTextContent('Stop');
});

test('the search card is there at once with its button, and its tick box keeps the choice', () => {
  localStorage.clear();
  const ask = { id: 'm1', role: 'assistant', content: 'Let me look that up.', web_search_needed: true, web_search_query: 'weather tomorrow', original_query: 'what is the weather tomorrow' };
  const run = jest.fn();
  render(<ChatMessage message={ask} onExecuteWebSearch={run} />);
  expect(screen.getByDisplayValue('weather tomorrow')).toBeInTheDocument();
  const box = screen.getByLabelText('Show me the search before it runs');
  expect(box).toBeChecked();
  fireEvent.click(box);
  expect(localStorage.getItem('zynkbot_search_ask_first')).toBe('false');
  fireEvent.click(screen.getByText('Search the Web'));
  expect(run).toHaveBeenCalledWith('m1', 'weather tomorrow', 'what is the weather tomorrow', undefined, 'Let me look that up.');
  expect(screen.queryByText('Search the Web')).not.toBeInTheDocument();
});

test('a dinner suggestion carries a Something else button with its words, and only when the page asks for it', () => {
  const onSomethingElse = jest.fn();
  const dinner = { role: 'assistant', content: 'You can make a chicken and broccoli stir-fry.' };
  const { rerender } = render(<ChatMessage message={dinner} />);
  expect(screen.queryByRole('button', { name: 'Something else' })).not.toBeInTheDocument();
  rerender(<ChatMessage message={dinner} onSomethingElse={onSomethingElse} />);
  fireEvent.click(screen.getByRole('button', { name: 'Something else' }));
  expect(onSomethingElse).toHaveBeenCalledTimes(1);
});

// Kept code: the week of dinners is set aside for 1.0 (utils/weekPlan.js). Set aside, no reply
// is offered the button, whatever it ends with; this test then runs the rest with the week on.
test('a week of suggested dinners carries a Choose your dinners button, only when the page asks for it', () => {
  const { dinnersToChoose, DINNERS_TO_CHOOSE } = require('../utils/dinnerAsk');
  const { setWeekPlanForTests, weekPlanOn } = require('../utils/weekPlan');
  const onChooseDinners = jest.fn();
  const week = { role: 'assistant', content: `Monday brisket, Tuesday tacos.\n\nNothing is planned yet. ${DINNERS_TO_CHOOSE}` };
  expect(weekPlanOn()).toBe(false);
  expect(dinnersToChoose(week)).toBe(false);
  setWeekPlanForTests(true);
  expect(dinnersToChoose(week)).toBe(true);
  expect(dinnersToChoose({ role: 'assistant', content: 'You can make a stir-fry.' })).toBe(false);
  expect(dinnersToChoose({ role: 'user', content: DINNERS_TO_CHOOSE })).toBe(false);
  const { rerender } = render(<ChatMessage message={week} />);
  expect(screen.queryByRole('button', { name: 'Choose your dinners' })).not.toBeInTheDocument();
  rerender(<ChatMessage message={week} onChooseDinners={onChooseDinners} />);
  fireEvent.click(screen.getByRole('button', { name: 'Choose your dinners' }));
  expect(onChooseDinners).toHaveBeenCalledTimes(1);
  setWeekPlanForTests(false);
});

// The number of memories recalled for a reply stands once, in the line that opens them
// (Matt, 2026-12-21: beside the name as well it was "redundant").
test('the recalled memories are counted in the line that opens them, and nowhere beside the name', () => {
  const mems = [{ id: 1, content: 'Sam plays the banjo' }, { id: 2, content: 'The dog is called Biscuit' }];
  const { rerender } = render(<ChatMessage message={{ id: 5, role: 'assistant', content: 'Hello.', recalled_memories: mems }} />);
  expect(screen.getByText('View 2 recalled memories')).toBeInTheDocument();
  expect(screen.queryByText(/^\s*2 memories\s*$/)).not.toBeInTheDocument();
  rerender(<ChatMessage message={{ id: 5, role: 'assistant', content: 'Hello.', recalled_memories: mems.slice(0, 1) }} />);
  expect(screen.getByText('View 1 recalled memory')).toBeInTheDocument();
  rerender(<ChatMessage message={{ id: 5, role: 'assistant', content: 'Hello.', recalled_memories: [] }} />);
  expect(screen.queryByText(/recalled memor/)).not.toBeInTheDocument();
});
