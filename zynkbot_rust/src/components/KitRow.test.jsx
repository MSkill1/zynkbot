import React, { useState } from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import KitRow from './KitRow';

const kits = [
  { id: 'grocery', name: 'Grocery', icon: '🛒', prompts: [{ label: 'My list', action: 'open_list' }] },
  { id: 'kitchen', name: 'Kitchen', icon: '🍳', prompts: [{ label: 'My kitchen', action: 'open_kitchen' }, { label: 'What can I make?', text: 'What can I make tonight?' }] },
];
function Host({ onPrompt, on = kits }) {
  const [open, setOpen] = useState(null);
  return <KitRow kitsOn={on} kitOpen={open} setKitOpen={setOpen} onPrompt={onPrompt} />;
}
beforeEach(() => localStorage.clear());

test('the Kits button opens a sheet of kit buttons; a kit with one message runs it and the sheet goes away', () => {
  const onPrompt = jest.fn();
  render(<Host onPrompt={onPrompt} />);
  expect(screen.queryByText(/Grocery/)).not.toBeInTheDocument();                // nothing but the button until it is tapped
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  expect(screen.getByRole('group', { name: 'Your kits and snap-ins' })).toBeInTheDocument();
  fireEvent.click(screen.getByText(/Grocery/));
  expect(onPrompt).toHaveBeenCalledWith(kits[0], kits[0].prompts[0]);          // one message: it runs
  expect(screen.queryByText(/Grocery/)).not.toBeInTheDocument();                // and the sheet is gone
  expect(screen.getByLabelText('Your kits and snap-ins')).toHaveAttribute('aria-expanded', 'false');
});

test('a kit with several messages shows them in the sheet, with a way back', () => {
  const onPrompt = jest.fn();
  render(<Host onPrompt={onPrompt} />);
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  fireEvent.click(screen.getByText(/Kitchen/));
  expect(screen.getByText(/What can I make\?/)).toBeInTheDocument();
  expect(screen.queryByText(/Grocery/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Back to the kits'));
  expect(screen.getByText(/Grocery/)).toBeInTheDocument();
  fireEvent.click(screen.getByText(/Kitchen/));
  fireEvent.click(screen.getByText(/What can I make\?/));
  expect(onPrompt).toHaveBeenCalledWith(kits[1], kits[1].prompts[1]);
  expect(screen.queryByText(/What can I make\?/)).not.toBeInTheDocument();
});

test('with no kit on there is no button', () => {
  render(<Host onPrompt={jest.fn()} on={[]} />);
  expect(screen.queryByLabelText('Your kits and snap-ins')).not.toBeInTheDocument();
});

test('on a phone the opener is a full button that says Kits & snap-ins, and opens the same sheet', () => {
  const onPrompt = jest.fn();
  function Big() { const [open, setOpen] = useState(null); return <KitRow big kitsOn={kits} kitOpen={open} setKitOpen={setOpen} onPrompt={onPrompt} />; }
  render(<Big />);
  const opener = screen.getByLabelText('Your kits and snap-ins');
  expect(opener).toHaveTextContent('Kits &snap-ins');
  expect(opener).toHaveStyle({ width: '100%', height: '100%' });
  fireEvent.click(opener);
  fireEvent.click(screen.getByText(/Grocery/));
  expect(onPrompt).toHaveBeenCalledWith(kits[0], kits[0].prompts[0]);
});

// "Change your answers" (KI-235, 2026-12-19): the way from where the kits are used to what
// each was told when it was switched on. Nothing in this list led there.
const asked = [
  { id: 'grocery', name: 'Grocery', icon: '🛒', prompts: [{ label: 'My list', action: 'open_list' }], questions: [{ id: 'store', text: 'Which store do you usually shop at?' }] },
  { id: 'kitchen', name: 'Kitchen', icon: '🍳', prompts: [{ label: 'My kitchen', action: 'open_kitchen' }], questions: [{ id: 'diet', text: 'Are you following a way of eating right now?' }] },
  { id: 'todo', name: 'To-do', icon: '✅', prompts: [{ label: 'My list', action: 'open_todo' }], questions: [] },
];
function Asked({ onAnswers, on = asked, big = false }) {
  const [open, setOpen] = useState(null);
  return <KitRow big={big} kitsOn={on} kitOpen={open} setKitOpen={setOpen} onPrompt={jest.fn()} onAnswers={onAnswers} />;
}

test('Change your answers, under the kits, asks which kit and hands that kit on; the sheet goes away', () => {
  const onAnswers = jest.fn();
  render(<Asked onAnswers={onAnswers} big />);
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  // On a phone the button says what the answers are.
  expect(screen.getByText('your preferences')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Change your answers'));
  expect(screen.getByText('Change your answers for:')).toBeInTheDocument();
  // Only the kits that asked something: To-do asked nothing.
  expect(screen.getByLabelText('Grocery: change your answers')).toBeInTheDocument();
  expect(screen.queryByText(/To-do/)).not.toBeInTheDocument();
  // The way back shows the kits again.
  fireEvent.click(screen.getByLabelText('Back to the kits'));
  expect(screen.getByText(/To-do/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Change your answers'));
  fireEvent.click(screen.getByLabelText('Kitchen: change your answers'));
  expect(onAnswers).toHaveBeenCalledWith(asked[1]);
  expect(screen.queryByText('Change your answers for:')).not.toBeInTheDocument();
  expect(screen.getByLabelText('Your kits and snap-ins')).toHaveAttribute('aria-expanded', 'false');
  // Opened again, the sheet starts at the kits, not at the second list.
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  expect(screen.getByText(/To-do/)).toBeInTheDocument();
});

test('with one kit that asked something, Change your answers goes straight to it', () => {
  const onAnswers = jest.fn();
  render(<Asked onAnswers={onAnswers} on={[asked[1], asked[2]]} />);
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  fireEvent.click(screen.getByText('Change your answers'));
  expect(onAnswers).toHaveBeenCalledWith(asked[1]);
  expect(screen.queryByText('Change your answers for:')).not.toBeInTheDocument();
});

test('no kit asked anything, or nowhere to send the person: no such button', () => {
  const { unmount } = render(<Asked onAnswers={jest.fn()} on={[asked[2]]} />);
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  expect(screen.queryByText('Change your answers')).not.toBeInTheDocument();
  unmount();
  render(<Asked on={asked} />);
  fireEvent.click(screen.getByLabelText('Your kits and snap-ins'));
  expect(screen.queryByText('Change your answers')).not.toBeInTheDocument();
});
