import React from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import { BackupIntro, BackupSteps, INTRO_SCREENS, screenMs } from './BackupTutorial';

beforeEach(() => { localStorage.clear(); });
afterEach(() => { jest.useRealTimers(); });

const words = () => screen.getByTestId('intro-words').textContent;
const turn = (i) => act(() => { jest.advanceTimersByTime(screenMs(INTRO_SCREENS[i]) + 10); });

// Matt, 2026-12-08: "words flashing across a screen ... this is your cloud backup".
test('the introduction turns its screens by itself and ends on the way to the steps', () => {
  jest.useFakeTimers();
  const onSteps = jest.fn();
  render(<BackupIntro onClose={() => {}} onSteps={onSteps} />);
  expect(words()).toBe('This is your cloud backup.');
  turn(0);
  expect(words()).toBe(INTRO_SCREENS[1]);
  for (let i = 1; i < INTRO_SCREENS.length; i += 1) turn(i);
  expect(screen.queryByTestId('intro-words')).toBeNull();
  fireEvent.click(screen.getByText('Show me the steps'));
  expect(onSteps).toHaveBeenCalled();
});

test('pause holds a screen, the arrows step, and it can be played again', () => {
  jest.useFakeTimers();
  render(<BackupIntro onClose={() => {}} onSteps={() => {}} />);
  fireEvent.click(screen.getByLabelText('Pause'));
  act(() => { jest.advanceTimersByTime(60000); });
  expect(words()).toBe(INTRO_SCREENS[0]);
  fireEvent.click(screen.getByLabelText('Next screen'));
  expect(words()).toBe(INTRO_SCREENS[1]);
  fireEvent.click(screen.getByLabelText('Back one screen'));
  expect(words()).toBe(INTRO_SCREENS[0]);
  for (let i = 0; i < INTRO_SCREENS.length; i += 1) fireEvent.click(screen.getByLabelText('Next screen'));
  fireEvent.click(screen.getByText(/Play it again/));
  expect(words()).toBe(INTRO_SCREENS[0]);
});

test('no screen of the introduction is long, and each stays up long enough to read', () => {
  for (const s of INTRO_SCREENS) {
    expect(s.split(/\s+/).length).toBeLessThanOrEqual(24);
    expect(screenMs(s)).toBeGreaterThanOrEqual(3500);
  }
});

const steps = (props = {}) => render(
  <BackupSteps bucketName="my-backups" onOpen={props.onOpen || (() => {})} fields={<div>the boxes</div>} saved={false} onShowKey={() => {}} onClose={props.onClose || (() => {})} />
);

test('the steps go one at a time, open the Cloudflare pages, and copy the bucket name', async () => {
  const onOpen = jest.fn();
  const writeText = jest.fn(async () => {});
  Object.assign(navigator, { clipboard: { writeText } });
  steps({ onOpen });
  expect(screen.getByText('Step 1 of 6')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Open Cloudflare sign-up'));
  expect(onOpen).toHaveBeenCalledWith('https://dash.cloudflare.com/sign-up');
  fireEvent.click(screen.getByText('Next'));
  fireEvent.click(screen.getByText('Open R2 in Cloudflare'));
  expect(onOpen).toHaveBeenLastCalledWith('https://dash.cloudflare.com/?to=/:account/r2/overview');
  fireEvent.click(screen.getByText('Next'));
  expect(screen.getByText('my-backups')).toBeInTheDocument();
  fireEvent.click(screen.getByText(/Copy the name/));
  expect(writeText).toHaveBeenCalledWith('my-backups');
  await screen.findByText('Copied');
  fireEvent.click(screen.getByText('Next'));
  // KI-148: the permission is named as Cloudflare names it.
  expect(screen.getByText('Object Read & Write')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Next'));
  expect(screen.getByText('the boxes')).toBeInTheDocument();
  // Matt, 2026-12-09: say what a mistake costs, where the secret is shown once.
  expect(screen.getByText(/you have to start over and make a new key/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Next'));
  // The last step says how a passphrase is used, here and on a new device.
  expect(screen.getByText(/a sentence of your own that Zynkbot turns into the key/)).toBeInTheDocument();
  expect(screen.getByText(/On a new device you type the same sentence in the same place/)).toBeInTheDocument();
});

test('the step you were on is kept for when you come back from the browser, until Done', () => {
  const onClose = jest.fn();
  const view = steps();
  fireEvent.click(screen.getByText('Next'));
  fireEvent.click(screen.getByText('Next'));
  view.unmount();
  steps({ onClose });
  expect(screen.getByText('Step 3 of 6')).toBeInTheDocument();
  for (let i = 0; i < 3; i += 1) fireEvent.click(screen.getByText('Next'));
  expect(screen.getByText('Step 6 of 6')).toBeInTheDocument();
  fireEvent.click(screen.getByText('Done'));
  expect(onClose).toHaveBeenCalled();
  expect(localStorage.getItem('zynk_backup_step')).toBeNull();
});
