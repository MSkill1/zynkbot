import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import { KitVoiceButton, VoiceCommandsModal, COMMAND_SECTIONS } from './VoiceCommands';

// Matt, 2026-12-09: "in each snap-in and kit, we should have a button to access the voice
// commands for that snap-in or kit."
test('a kit window\'s button opens that kit\'s commands alone, with a way to the rest', () => {
  render(<KitVoiceButton section="Kitchen kit" />);
  expect(screen.queryByRole('dialog')).toBeNull();
  fireEvent.click(screen.getByText('Voice commands'));
  expect(screen.getByRole('dialog', { name: 'Voice Commands' })).toBeInTheDocument();
  const kitchen = COMMAND_SECTIONS.find((s) => s.title === 'Kitchen kit');
  expect(screen.getByText('Kitchen kit')).toBeInTheDocument();
  expect(screen.getByText(kitchen.items[0].cmd)).toBeInTheDocument();   // open, not folded
  expect(screen.queryByText('Grocery kit')).toBeNull();
  fireEvent.click(screen.getByText('Show all voice commands'));
  expect(screen.getByText('Grocery kit')).toBeInTheDocument();
  expect(screen.queryByText('Show all voice commands')).toBeNull();
  fireEvent.click(screen.getByLabelText('Close'));
  expect(screen.queryByRole('dialog')).toBeNull();
});

test('the page opened from the Voice window shows every group', () => {
  render(<VoiceCommandsModal onClose={() => {}} />);
  for (const s of COMMAND_SECTIONS) expect(screen.getByText(s.title)).toBeInTheDocument();
  expect(screen.queryByText('Show all voice commands')).toBeNull();
});

test('each kit window names a group that exists, and an unknown one shows no button', () => {
  for (const title of ['Your to-do list', 'Grocery kit', 'Kitchen kit', 'Diet snap-in', 'Scanner kit']) {
    expect(COMMAND_SECTIONS.some((s) => s.title === title)).toBe(true);
  }
  const { container } = render(<KitVoiceButton section="No such kit" />);
  expect(container).toBeEmptyDOMElement();
});
