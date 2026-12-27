import React, { useState } from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import FeatureTour, { TOURS, playTour } from './FeatureTour';
import ControlsPage from './ControlsPage';
import { screenMs } from './BackupTutorial';

function Host({ start = 'sync', onClose = () => {} }) {
  const [id, setId] = useState(start);
  return id ? <FeatureTour tourId={id} onGo={setId} onClose={() => { setId(null); onClose(); }} /> : <div>closed</div>;
}
const words = () => screen.getByTestId('tour-words').textContent;

beforeEach(() => jest.useFakeTimers());
afterEach(() => jest.useRealTimers());

test('every tour has screens, a title, and leads only to tours that exist', () => {
  const ids = Object.keys(TOURS);
  expect(ids.length).toBeGreaterThanOrEqual(12);
  for (const id of ids) {
    const t = TOURS[id];
    expect(t.title).toBeTruthy();
    expect(t.screens.length).toBeGreaterThanOrEqual(4);
    expect(t.related.length).toBeGreaterThanOrEqual(2);
    for (const r of t.related) {
      expect(TOURS[r]).toBeTruthy();
      expect(r).not.toBe(id);
    }
    // Short enough to read large on a phone. The wording is Matt's (17 December 2026); his
    // longest screen is 324 letters, and a screen stays up longer the more words it has.
    for (const s of t.screens) expect(s.length).toBeLessThanOrEqual(340);
  }
  // No tour is a dead end for the others: each can be reached from another one.
  for (const id of ids.filter((i) => i !== 'start')) {
    expect(ids.some((other) => other !== id && TOURS[other].related.includes(id))).toBe(true);
  }
});

test('the screens turn by themselves, can be paused and stepped, and end on the tours that follow', () => {
  const onClose = jest.fn();
  render(<Host onClose={onClose} />);
  const t = TOURS.sync;
  expect(screen.getByRole('dialog', { name: 'Tour: ZynkSync' })).toBeInTheDocument();
  expect(words()).toBe(t.screens[0]);
  act(() => { jest.advanceTimersByTime(screenMs(t.screens[0]) + 50); });
  expect(words()).toBe(t.screens[1]);
  // Paused: it stays, however long.
  fireEvent.click(screen.getByLabelText('Pause'));
  act(() => { jest.advanceTimersByTime(60000); });
  expect(words()).toBe(t.screens[1]);
  fireEvent.click(screen.getByLabelText('Back one screen'));
  expect(words()).toBe(t.screens[0]);
  // Step to the end.
  for (let i = 0; i < t.screens.length; i++) fireEvent.click(screen.getByLabelText('Next screen'));
  expect(screen.getByText('That is ZynkSync.')).toBeInTheDocument();
  for (const r of t.related) expect(screen.getByText(TOURS[r].title)).toBeInTheDocument();
  // A related tour starts at its own first screen.
  fireEvent.click(screen.getByText(TOURS.link.title));
  expect(screen.getByRole('dialog', { name: 'Tour: ZynkLink' })).toBeInTheDocument();
  expect(words()).toBe(TOURS.link.screens[0]);
  fireEvent.click(screen.getByLabelText('Close the tour'));
  expect(onClose).toHaveBeenCalled();
  expect(screen.getByText('closed')).toBeInTheDocument();
});

test('Play it again starts over, and Done closes', () => {
  const onClose = jest.fn();
  render(<Host start="kits" onClose={onClose} />);
  for (let i = 0; i < TOURS.kits.screens.length; i++) fireEvent.click(screen.getByLabelText('Next screen'));
  fireEvent.click(screen.getByText(/Play it again/));
  expect(words()).toBe(TOURS.kits.screens[0]);
  for (let i = 0; i < TOURS.kits.screens.length; i++) fireEvent.click(screen.getByLabelText('Next screen'));
  fireEvent.click(screen.getByText('Done'));
  expect(onClose).toHaveBeenCalled();
});

test("a page with a tour shows a Tour button that asks the app to play it; a page without one shows none", () => {
  const heard = [];
  const listen = (e) => heard.push(e.detail);
  window.addEventListener('zynk-tour', listen);
  const { unmount } = render(<ControlsPage title="ZynkSync" tour="sync" onClose={() => {}}>x</ControlsPage>);
  fireEvent.click(screen.getByTitle('Play the tour: ZynkSync'));
  expect(heard).toEqual(['sync']);
  unmount();
  render(<ControlsPage title="About" onClose={() => {}}>x</ControlsPage>);
  expect(screen.queryByText(/Tour/)).not.toBeInTheDocument();
  // A name that is no tour plays nothing.
  playTour('no-such-tour');
  expect(heard).toEqual(['sync']);
  window.removeEventListener('zynk-tour', listen);
});

test("a page's Tour button pulses until its tour has been started once", () => {
  localStorage.removeItem('zynkbot_tours_played');
  const { unmount } = render(<ControlsPage title="Kitchen" tour="kitchen" onClose={() => {}}>x</ControlsPage>);
  const button = screen.getByTitle(/Play the tour/);
  expect(button.className).toContain('new');
  fireEvent.click(button);
  expect(button.className).not.toContain('new');
  unmount();
  // Played stays played, and another page's tour is still new.
  render(<ControlsPage title="Kitchen" tour="kitchen" onClose={() => {}}>x</ControlsPage>);
  expect(screen.getByTitle(/Play the tour/).className).not.toContain('new');
  render(<ControlsPage title="Grocery" tour="grocery" onClose={() => {}}>y</ControlsPage>);
  expect(screen.getAllByTitle(/Play the tour/)[1].className).toContain('new');
});
