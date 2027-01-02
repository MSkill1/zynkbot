import React from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import { PLAY_COPY_WORDS, forThisCopy, useSellsHere, dailyCheckLine } from './playCopy';
import { TOURS } from '../components/FeatureTour';
import { INTRO_SCREENS, INTRO_SCREENS_HOSTED, INTRO_SCREENS_BETA } from '../components/BackupTutorial';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));

const everySentence = [
  ...Object.values(TOURS).flatMap((t) => t.screens),
  ...INTRO_SCREENS, ...INTRO_SCREENS_HOSTED, ...INTRO_SCREENS_BETA,
].filter((t) => typeof t === 'string');
const namesThePrice = (t) => /\$3 a month|\$30 a year/.test(t);

test('each sentence with a Play Store version is a sentence the tours really show', () => {
  // A tour sentence that is reworded must not lose its Play Store version unnoticed.
  for (const written of Object.keys(PLAY_COPY_WORDS)) expect(everySentence).toContain(written);
});

test('a Play Store copy shows no tour sentence with the price of Zynk Backup; every other copy shows the tours as written', () => {
  expect(everySentence.filter(namesThePrice)).toHaveLength(3);
  expect(everySentence.map((t) => forThisCopy(t, false)).filter(namesThePrice)).toEqual([]);
  expect(everySentence.map((t) => forThisCopy(t, true))).toEqual(everySentence);
});

function Line() {
  const sells = useSellsHere();
  return <div>{forThisCopy('With Zynk Backup we store it for you, for $3 a month or $30 a year. Nothing to set up.', sells)}</div>;
}

test('the app says which copy this is, and until it answers the sentence is as written', async () => {
  mockInvoke.mockImplementation(async (cmd) => (cmd === 'zynk_backup_pay_here' ? false : null));
  render(<Line />);
  expect(screen.getByText(/for \$3 a month or \$30 a year/)).toBeInTheDocument();
  expect(await screen.findByText('With Zynk Backup we store it for you. Nothing to set up.')).toBeInTheDocument();
});

test('a copy that sells keeps the price, and so does one where the app cannot be asked', async () => {
  mockInvoke.mockImplementation(async () => true);
  const { unmount } = render(<Line />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('zynk_backup_pay_here'));
  expect(screen.getByText(/for \$3 a month or \$30 a year/)).toBeInTheDocument();
  unmount();
  mockInvoke.mockImplementation(() => { throw new Error('not in the app'); });
  render(<Line />);
  expect(screen.getByText(/for \$3 a month or \$30 a year/)).toBeInTheDocument();
});

test('a Play Store copy says its daily check is for the model lists and that versions come through the Play Store', () => {
  expect(dailyCheckLine(false)).toContain('for the current lists of cloud models');
  expect(dailyCheckLine(false)).toContain('New versions of Zynkbot come through the Play Store.');
  expect(dailyCheckLine(false)).not.toContain('for a new version');
  // Every other copy, and any copy until the app has answered, keeps the line as it was.
  expect(dailyCheckLine(true)).toBe('Check containai.ai once a day for a new version. The request says which version and platform you run, nothing else.');
  // Both say what the request carries.
  for (const sells of [true, false]) expect(dailyCheckLine(sells)).toContain('The request says which version and platform you run, nothing else.');
});
