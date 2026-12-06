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

test('the row starts open, folds into its tab, slides out again, and remembers', () => {
  const onPrompt = jest.fn();
  const { unmount } = render(<Host onPrompt={onPrompt} />);
  fireEvent.click(screen.getByText(/Grocery/));
  expect(onPrompt).toHaveBeenCalledWith(kits[0], kits[0].prompts[0]);          // one message: it runs
  fireEvent.click(screen.getByLabelText('Hide your kits and snap-ins'));
  expect(screen.queryByText(/Grocery/)).not.toBeInTheDocument();
  expect(screen.queryByText(/Kitchen/)).not.toBeInTheDocument();
  expect(screen.getByLabelText('Show your kits and snap-ins')).toHaveAttribute('aria-expanded', 'false');
  unmount();
  render(<Host onPrompt={onPrompt} />);                                          // the next start: still folded
  expect(screen.queryByText(/Grocery/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText('Show your kits and snap-ins'));
  expect(screen.getByText(/Grocery/)).toBeInTheDocument();
  expect(localStorage.getItem('zynkbot_kits_row_shut')).toBe('0');
});

test('a kit with several messages shows them in place, with a way back', () => {
  const onPrompt = jest.fn();
  render(<Host onPrompt={onPrompt} />);
  fireEvent.click(screen.getByText(/Kitchen/));
  expect(screen.queryByLabelText('Hide your kits and snap-ins')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText(/What can I make\?/));
  expect(onPrompt).toHaveBeenCalledWith(kits[1], kits[1].prompts[1]);
  fireEvent.click(screen.getByLabelText('Back to the kits'));
  expect(screen.getByLabelText('Hide your kits and snap-ins')).toBeInTheDocument();
});

test('with no kit on there is no row and no tab', () => {
  const { container } = render(<Host on={[]} onPrompt={() => {}} />);
  expect(container).toBeEmptyDOMElement();
});
