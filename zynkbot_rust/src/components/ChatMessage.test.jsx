import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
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
