/* eslint-disable testing-library/no-node-access, testing-library/prefer-find-by */
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import QuickQuestionModal from './QuickQuestionModal';

// react-scripts resets mocks before each test, so the bridge is given its behaviour in beforeEach.
const mockInvoke = jest.fn();
const bridge = async (cmd) => {
  if (cmd === 'send_message_with_memory') return { reply_text: 'Fixed.' };
  if (cmd === 'set_session_title') return null;
  if (cmd === 'get_conversation_messages') return [
    { id: 1, role: 'user', content: 'how tall is Everest', created_at: '2026-12-01T10:00:00Z' },
    { id: 2, role: 'assistant', content: 'About 8,849 metres.', created_at: '2026-12-01T10:00:05Z' },
  ];
  throw new Error('unexpected ' + cmd);
};
beforeEach(() => { mockInvoke.mockImplementation(bridge); localStorage.clear(); });
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('./VoiceButton', () => () => null);
jest.mock('./ChatMessage', () => ({ message }) => require('react').createElement('div', null, message.content));
jest.mock('./ControlsPage', () => ({ children, title }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), children);
});

const open = () => render(<QuickQuestionModal isOpen onClose={() => {}} userId="u" backend="local" containmentMode="off" isMobile={false} />);
const sent = () => mockInvoke.mock.calls.filter((c) => c[0] === 'send_message_with_memory').map((c) => c[1]);

test('Ask sends without a mode; Fix the text sends in Editing mode and only the text comes back', async () => {
  open();
  expect(screen.getByRole('radio', { name: 'Ask' })).toHaveAttribute('aria-checked', 'true');
  fireEvent.change(screen.getByPlaceholderText('Type or dictate a question…'), { target: { value: 'how far is the moon' } });
  fireEvent.click(screen.getByRole('button', { name: 'Ask' }));
  await waitFor(() => expect(sent()).toHaveLength(1));
  expect(sent()[0].mode).toBeUndefined();
  expect(sent()[0].conversationHistory).toEqual([]);

  fireEvent.click(screen.getByRole('radio', { name: 'Fix the text' }));
  expect(screen.getByRole('button', { name: 'Fix' })).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('Type, paste or dictate the text to fix…'), { target: { value: 'me and him goes to the store' } });
  fireEvent.click(screen.getByRole('button', { name: 'Fix' }));
  await waitFor(() => expect(sent()).toHaveLength(2));
  expect(sent()[1].mode).toBe('editing');
  expect(sent()[1].message).toBe('me and him goes to the store');
  await waitFor(() => expect(screen.getByText('Fixed.')).toBeInTheDocument());
});

test('the choice is kept for the next open', () => {
  const { unmount } = open();
  fireEvent.click(screen.getByRole('radio', { name: 'Fix the text' }));
  unmount();
  open();
  expect(screen.getByRole('radio', { name: 'Fix the text' })).toHaveAttribute('aria-checked', 'true');
  expect(screen.getByRole('button', { name: 'Fix' })).toBeInTheDocument();
});

test('Translate sends in Translate mode with the chosen language, and the choice of both is kept', async () => {
  const { unmount } = open();
  fireEvent.click(screen.getByRole('radio', { name: 'Translate' }));
  expect(screen.getByLabelText('Translate to')).toHaveValue('Spanish');
  expect(screen.getByText('Text already in Spanish comes back in English.')).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('Type, paste or dictate the text to translate…'), { target: { value: 'where is the station' } });
  fireEvent.click(screen.getByRole('button', { name: 'Go' }));
  await waitFor(() => expect(sent()).toHaveLength(1));
  expect(sent()[0].mode).toBe('translate:Spanish');
  expect(sent()[0].message).toBe('where is the station');
  expect(sent()[0].skipMemoryStorage).toBe(true);

  fireEvent.change(screen.getByLabelText('Translate to'), { target: { value: 'French' } });
  fireEvent.change(screen.getByPlaceholderText('Type, paste or dictate the text to translate…'), { target: { value: 'good morning' } });
  fireEvent.click(screen.getByRole('button', { name: 'Go' }));
  await waitFor(() => expect(sent()).toHaveLength(2));
  expect(sent()[1].mode).toBe('translate:French');

  unmount();
  open();
  expect(screen.getByRole('radio', { name: 'Translate' })).toHaveAttribute('aria-checked', 'true');
  expect(screen.getByLabelText('Translate to')).toHaveValue('French');
});

test('a device that had Fix the text chosen before there were three choices still opens on it', () => {
  localStorage.setItem('zynk_quick_fix', '1');
  open();
  expect(screen.getByRole('radio', { name: 'Fix the text' })).toHaveAttribute('aria-checked', 'true');
});

test('a quick question makes no memories, and Quick History sits with the controls at the top', async () => {
  open();
  fireEvent.change(screen.getByPlaceholderText('Type or dictate a question…'), { target: { value: 'how far is the moon' } });
  fireEvent.click(screen.getByRole('button', { name: 'Ask' }));
  await waitFor(() => expect(sent()).toHaveLength(1));
  expect(sent()[0].skipMemoryStorage).toBe(true);

  const history = screen.getByRole('button', { name: /Quick History/ });
  // Before the question box in the page, not at its foot.
  expect(history.compareDocumentPosition(screen.getByPlaceholderText('Type or dictate a question…')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(screen.queryByText('Earlier')).not.toBeInTheDocument();
  fireEvent.click(history);
  expect(await screen.findByText('how tall is Everest')).toBeInTheDocument();
  expect(screen.getByText('About 8,849 metres.')).toBeInTheDocument();
  expect(history).toHaveAttribute('aria-expanded', 'true');
  fireEvent.click(history);
  await waitFor(() => expect(screen.queryByText('how tall is Everest')).not.toBeInTheDocument());
});

// Matt, 2026-12-28: "you should have a checkbox for insert paragraph breaks".
test('Fix the text has a box for paragraph breaks; checked, the mode says so, and the box is kept', async () => {
  const view = open();
  // The box belongs to Fix the text: Ask does not show it.
  expect(screen.queryByRole('checkbox', { name: /Add paragraph breaks/ })).toBeNull();
  fireEvent.click(screen.getByRole('radio', { name: 'Fix the text' }));
  const box = screen.getByRole('checkbox', { name: /Add paragraph breaks/ });
  expect(box).not.toBeChecked();
  fireEvent.change(screen.getByPlaceholderText('Type, paste or dictate the text to fix…'), { target: { value: 'one thing. another thing.' } });
  fireEvent.click(screen.getByRole('button', { name: 'Fix' }));
  await waitFor(() => expect(sent()).toHaveLength(1));
  expect(sent()[0].mode).toBe('editing');
  await waitFor(() => expect(screen.getByText('Fixed.')).toBeInTheDocument());

  fireEvent.click(box);
  fireEvent.change(screen.getByPlaceholderText('Type, paste or dictate the text to fix…'), { target: { value: 'one thing. another thing.' } });
  fireEvent.click(screen.getByRole('button', { name: 'Fix' }));
  await waitFor(() => expect(sent()).toHaveLength(2));
  expect(sent()[1].mode).toBe('editing:paragraphs');

  // Opened again, the box is still checked.
  view.unmount();
  open();
  expect(screen.getByRole('checkbox', { name: /Add paragraph breaks/ })).toBeChecked();
});
