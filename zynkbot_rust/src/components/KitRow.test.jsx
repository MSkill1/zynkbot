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

// The "Change your answers" button left this list on 2026-12-21 (Matt: "take the button out
// of the pop-up"); a kit's answers are changed on its card, under "Your answers".
test('the list holds the kits and no button for changing answers', () => {
  const asked = [
    { id: 'kitchen', name: 'Kitchen', questions: [{ id: 'diet' }], prompts: [{ label: 'Kitchen', action: 'open_kitchen' }] },
    { id: 'grocery', name: 'Grocery', questions: [{ id: 'store' }], prompts: [{ label: 'Grocery', action: 'open_list' }] },
  ];
  render(<KitRow kitsOn={asked} kitOpen={null} setKitOpen={jest.fn()} onPrompt={jest.fn()} />);
  fireEvent.click(screen.getByText(/Kits/));
  expect(screen.getByText('Kitchen')).toBeInTheDocument();
  expect(screen.queryByText('Change your answers')).not.toBeInTheDocument();
});
