import React from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import { BackupIntro, BackupSteps, INTRO_SCREENS, INTRO_SCREENS_HOSTED, INTRO_SCREENS_BETA, screenMs } from './BackupTutorial';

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

// Zynk Backup (2026-12-09): where it can be bought, the introduction is about it alone.
// It first named storage of one's own as "the free way"; Matt, the same day: "I don't
// want any reference to any kind of free way to do this."
test('where Zynk Backup can be bought the introduction speaks of it alone, and ends on it', () => {
  const onSteps = jest.fn();
  const onClose = jest.fn();
  render(<BackupIntro hosted onClose={onClose} onSteps={onSteps} />);
  fireEvent.click(screen.getByLabelText('Pause'));
  const seen = [];
  for (let i = 0; i < INTRO_SCREENS_HOSTED.length; i += 1) { seen.push(words()); fireEvent.click(screen.getByLabelText('Next screen')); }
  expect(seen).toEqual(INTRO_SCREENS_HOSTED);
  // The same opening, so nothing jumps when the answer about the service arrives late.
  expect(seen.slice(0, 5)).toEqual(INTRO_SCREENS.slice(0, 5));
  expect(seen.join(' ')).toMatch(/With Zynk Backup we store it for you, for \$3 a month or \$30 a year\. Nothing to set up\./);
  expect(seen.join(' ')).not.toMatch(/two ways|free|Cloudflare|of your own|fiddly|Either way/i);
  // Who stores it is no longer only "the company": that screen is reworded.
  expect(seen).not.toContain('The company that stores it cannot read it. Neither can we.');
  expect(screen.queryByText('Set up storage of my own')).toBeNull();
  expect(screen.queryByText('Show me the steps')).toBeNull();
  fireEvent.click(screen.getByText('Use Zynk Backup'));
  expect(onClose).toHaveBeenCalled();
  expect(onSteps).not.toHaveBeenCalled();
});

// Matt, 2026-12-21: "we need the introduction about Zynk Backup". Before the opening a beta
// tester uses it free; the introduction had led a new tester to the setup at Cloudflare.
test('before Zynk Backup opens the introduction tells a beta tester of it, and ends on its sign-in', () => {
  const onSteps = jest.fn();
  const onClose = jest.fn();
  const onUse = jest.fn();
  render(<BackupIntro beta onClose={onClose} onSteps={onSteps} onUse={onUse} />);
  fireEvent.click(screen.getByLabelText('Pause'));
  const seen = [];
  for (let i = 0; i < INTRO_SCREENS_BETA.length; i += 1) { seen.push(words()); fireEvent.click(screen.getByLabelText('Next screen')); }
  expect(seen).toEqual(INTRO_SCREENS_BETA);
  // The same opening as the other two, so nothing jumps when the answer about the service arrives late.
  expect(seen.slice(0, 5)).toEqual(INTRO_SCREENS.slice(0, 5));
  expect(seen).toContain('During the beta, Zynk Backup stores it for you, free. Nothing to set up.');
  expect(seen.join(' ')).not.toMatch(/Cloudflare|of your own|fiddly|ten minutes|\$|a month|a year/i);
  expect(screen.queryByText('Show me the steps')).toBeNull();
  fireEvent.click(screen.getByText('Use Zynk Backup'));
  expect(onUse).toHaveBeenCalled();
  expect(onClose).not.toHaveBeenCalled();
  expect(onSteps).not.toHaveBeenCalled();
});

test('no screen of the introduction is long, and each stays up long enough to read', () => {
  for (const s of [...INTRO_SCREENS, ...INTRO_SCREENS_HOSTED, ...INTRO_SCREENS_BETA]) {
    expect(s.split(/\s+/).length).toBeLessThanOrEqual(24);
    expect(screenMs(s)).toBeGreaterThanOrEqual(3500);
  }
});

const steps = (props = {}) => render(
  <BackupSteps hosted={Boolean(props.hosted)} bucketName="my-backups" onOpen={props.onOpen || (() => {})} fields={<div>the boxes</div>} saved={false} onShowKey={() => {}} onClose={props.onClose || (() => {})} />
);

// Matt, 2026-12-09: where Zynk Backup is offered, nothing names a free way, and that
// includes the set-up steps a device with storage of its own can still open.
test('where Zynk Backup is offered, the set-up steps do not say what is free', () => {
  localStorage.clear();
  const { container, unmount } = steps({ hosted: true });
  expect(screen.getByText(/The account is yours, not ours\./)).toBeInTheDocument();
  expect(container.textContent).not.toMatch(/free/i);
  fireEvent.click(screen.getByText('Next'));
  expect(screen.getByText(/may ask for a payment method\./)).toBeInTheDocument();
  expect(container.textContent).not.toMatch(/free/i);
  unmount();
  localStorage.clear();
  steps();
  expect(screen.getByText(/The account is free, and it is yours, not ours\./)).toBeInTheDocument();
  localStorage.clear();
});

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
