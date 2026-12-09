import React from 'react';
import { render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';
import KnowledgeBasePanel from './KnowledgeBasePanel';

const mockInvoke = jest.fn();
beforeEach(() => { mockInvoke.mockImplementation(async () => '/home/someone/kb'); });
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));

test('the page opens with what the KB button is and what each tap does', async () => {
  render(<KnowledgeBasePanel userId="u" />);
  expect(await screen.findByText('This is the KB button.')).toBeInTheDocument();
  expect(screen.getByText(/KB is short for Knowledge Base: your own documents/)).toBeInTheDocument();
  expect(screen.getByText('Tap once')).toBeInTheDocument();
  expect(screen.getByText(/"KB Locked": every question is answered from your documents/)).toBeInTheDocument();
  expect(screen.getByText('Tap a third time')).toBeInTheDocument();
});
