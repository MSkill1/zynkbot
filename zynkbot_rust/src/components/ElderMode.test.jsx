import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import ElderMode, { dialable, readContact } from './ElderMode';

const mockOpenUrl = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: jest.fn() }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: (...a) => mockOpenUrl(...a) }));
jest.mock('./VoiceButton', () => {
  const React = require('react');
  return React.forwardRef(function VoiceButton(props, ref) { return <button type="button">Microphone</button>; });
});

const base = () => ({
  messages: [], isLoading: false, waiting: null, onStop: jest.fn(),
  input: '', setInput: jest.fn(), inputRef: React.createRef(), onSend: jest.fn(),
  voiceButtonRef: React.createRef(), onTranscript: jest.fn(), onLive: jest.fn(),
  onExecuteWebSearch: jest.fn(), sessionId: 's', userId: 'u',
  onReminders: jest.fn(), onGrocery: jest.fn(), onEverything: jest.fn(),
  onPhone: false, heyZynkOn: false, onHeyZynkOff: jest.fn(),
});

beforeEach(() => { localStorage.clear(); mockOpenUrl.mockReset(); });

test('the first screen holds the few large buttons and none of the app\'s own words', () => {
  const p = base();
  render(<ElderMode {...p} />);
  for (const name of ['Talk to Zynkbot', 'Reminders', 'Grocery list', 'Everything else']) expect(screen.getByRole('button', { name })).toBeInTheDocument();
  expect(screen.queryByText(/kit|snap-in|model|ZynkSync|ZynkLink/i)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Reminders' }));
  fireEvent.click(screen.getByRole('button', { name: 'Grocery list' }));
  fireEvent.click(screen.getByRole('button', { name: 'Everything else' }));
  expect(p.onReminders).toHaveBeenCalledTimes(1);
  expect(p.onGrocery).toHaveBeenCalledTimes(1);
  expect(p.onEverything).toHaveBeenCalledTimes(1);
});

test('a person to call is typed in once, kept on the device, and the button dials on a phone', () => {
  const p = { ...base(), onPhone: true };
  const { unmount } = render(<ElderMode {...p} />);
  expect(screen.queryByRole('button', { name: /^Call / })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Add a person to call' }));
  fireEvent.change(screen.getByLabelText('Their name'), { target: { value: 'Ana' } });
  fireEvent.change(screen.getByLabelText('Their phone number'), { target: { value: '+1 (555) 010-0199' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(readContact()).toEqual({ name: 'Ana', phone: '+1 (555) 010-0199' });
  unmount();
  render(<ElderMode {...p} />);
  fireEvent.click(screen.getByRole('button', { name: 'Call Ana' }));
  expect(mockOpenUrl).toHaveBeenCalledWith('tel:+15550100199');
});

test('on a computer the Call button shows the number instead of dialing', () => {
  localStorage.setItem('zynkbot_elder_contact', JSON.stringify({ name: 'Ana', phone: '555 010 0199' }));
  render(<ElderMode {...base()} />);
  fireEvent.click(screen.getByRole('button', { name: 'Call Ana' }));
  expect(mockOpenUrl).not.toHaveBeenCalled();
  expect(screen.getByRole('status')).toHaveTextContent('Ana: 555 010 0199');
  expect(dialable('555 010 0199')).toBe('5550100199');
});

test('with "Hey Zynk" on, the screen says so in plain words and one button stops it', () => {
  const p = { ...base(), onPhone: true, heyZynkOn: true };
  const { rerender } = render(<ElderMode {...p} />);
  expect(screen.getByText(/listens all day for the two words/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /Stop listening/ }));
  expect(p.onHeyZynkOff).toHaveBeenCalledTimes(1);
  rerender(<ElderMode {...p} heyZynkOn={false} />);
  expect(screen.queryByText(/listens all day/)).not.toBeInTheDocument();
});

test('Talk to Zynkbot opens a plain conversation: the messages, a box, Send, and Home', () => {
  const p = { ...base(), input: 'When is my eye appointment?',
    messages: [{ id: 1, role: 'user', content: 'Hello' }, { id: 2, role: 'assistant', content: 'Good morning.',
      recalled_memories: [{ id: 9, content: 'Sam keeps the spare key in the blue tin.', created_at: '2026-12-10T15:00:00Z' }] }] };
  render(<ElderMode {...p} />);
  fireEvent.click(screen.getByRole('button', { name: 'Talk to Zynkbot' }));
  expect(screen.getByText('Good morning.')).toBeInTheDocument();
  // What the reply could draw on stands open under it, with the day it was stored.
  expect(screen.getByText('From what you have told me:')).toBeInTheDocument();
  expect(screen.getByText('December 10, 2026:')).toBeInTheDocument();
  expect(screen.queryByText(/View .*recalled memor/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  expect(p.onSend).toHaveBeenCalledWith('When is my eye appointment?');
  fireEvent.click(screen.getByRole('button', { name: '‹ Home' }));
  expect(screen.getByRole('button', { name: 'Talk to Zynkbot' })).toBeInTheDocument();
});

test('while a reply is on its way the conversation says so and offers Stop', () => {
  const p = { ...base(), isLoading: true, waiting: 'Zynkbot is thinking…' };
  render(<ElderMode {...p} />);
  fireEvent.click(screen.getByRole('button', { name: 'Talk to Zynkbot' }));
  expect(screen.getByRole('status')).toHaveTextContent('Zynkbot is thinking…');
  fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
  expect(p.onStop).toHaveBeenCalledTimes(1);
  expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
});

// 2026-12-23, two things the first version left out. A reply that is being written out
// carries its own Stop, as in the usual app; before, Stop was offered only until the first
// words arrived.
test('a reply that is being written out carries Stop, and a finished one does not', () => {
  const writing = { id: 2, role: 'assistant', content: 'Your eye appointment is', isStreaming: true };
  const p = { ...base(), isLoading: true, messages: [{ id: 1, role: 'user', content: 'When is my eye appointment?' }, writing] };
  const { rerender } = render(<ElderMode {...p} />);
  fireEvent.click(screen.getByRole('button', { name: 'Talk to Zynkbot' }));
  fireEvent.click(screen.getByRole('button', { name: 'Stop this reply' }));
  expect(p.onStop).toHaveBeenCalledTimes(1);
  rerender(<ElderMode {...p} isLoading={false} messages={[p.messages[0], { ...writing, content: 'Your eye appointment is on Friday.', isStreaming: false }]} />);
  expect(screen.queryByRole('button', { name: 'Stop this reply' })).not.toBeInTheDocument();
});

// The usual app's Stop button for a ringing reminder is handed in by App.jsx (`ring`) and
// stands at the top of the first screen and of the conversation.
test('what is ringing is shown at the top of the first screen and of the conversation', () => {
  const ring = <button type="button">Reminder: Take the evening pills · Stop</button>;
  const { rerender } = render(<ElderMode {...base()} ring={ring} />);
  expect(screen.getByRole('button', { name: 'Reminder: Take the evening pills · Stop' })).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Talk to Zynkbot' }));
  expect(screen.getByRole('button', { name: 'Reminder: Take the evening pills · Stop' })).toBeInTheDocument();
  rerender(<ElderMode {...base()} ring={null} />);
  expect(screen.queryByRole('button', { name: /· Stop/ })).not.toBeInTheDocument();
});
