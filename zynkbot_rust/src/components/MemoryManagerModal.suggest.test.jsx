import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import '@testing-library/jest-dom';
import MemoryManagerModal from './MemoryManagerModal';

// "Suggest one" in the passphrase part of the backup key window (2026-12-09): five everyday
// words a person can read, write down and type again, offered because the two boxes hide
// what is typed. How the words are picked is tested in utils/passphraseWords.test.js; here
// the generator is stood in for, so each test knows which words come next.
const mockInvoke = jest.fn();
const mockSuggest = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: jest.fn() }));
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: async () => true }));
jest.mock('../utils/passphraseWords', () => ({ suggestPassphrase: (...a) => mockSuggest(...a) }));
jest.mock('./MemoryReportModal', () => () => null);
jest.mock('./MemoryGraphModal', () => () => null);
// The Storage panel, as far as these tests need it: its "show the key" opens the key window.
jest.mock('./CloudBackupSettings', () => function Storage({ onShowKey }) {
  return <button onClick={onShowKey}>show the key</button>;
});

const FIRST = 'apple river tiger cloud lemon';
const SECOND = 'ocean panda robin sugar tulip';
const THIRD = 'eagle wagon olive daisy koala';
const WRITE_IT_DOWN = 'Write it down before you go on. Nobody can recover it for you.';
const NEW_WORDS = 'These are new words. If you already set a passphrase on another device, type that one instead.';
const KEY = 'd'.repeat(64);

let app;
beforeEach(() => {
  localStorage.clear();
  // The test runner clears what a stand-in answers before every test: say it again.
  mockSuggest.mockReset();
  [FIRST, SECOND, THIRD].forEach((words) => mockSuggest.mockReturnValueOnce(words));
  mockInvoke.mockReset();
  app = {
    get_backup_key_status: { key: 'k'.repeat(64), acknowledged: false },
    get_r2_config_status: { configured: true, zynk: false, offered: false },
    list_memories: [], get_namespaces: [], list_requested_memory_ids: [],
    derive_key_from_passphrase: KEY,
  };
  mockInvoke.mockImplementation(async (cmd, args) => {
    const answer = app[cmd];
    if (answer instanceof Error) throw answer.message;
    return typeof answer === 'function' ? answer(args) : (answer ?? {});
  });
});
const called = (cmd) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).length;
const press = (name) => fireEvent.click(screen.getByRole('button', { name }));
const type = (box, value) => fireEvent.change(box, { target: { value } });
const first = () => screen.getByPlaceholderText('Passphrase (min 8 characters)');
const second = () => screen.getByPlaceholderText('Confirm passphrase');
const shown = () => screen.getByTestId('passphrase-suggestion');
// Backup with a key that was never saved opens the key window; its passphrase part is one press on.
const openPassphrasePart = async () => {
  render(<MemoryManagerModal isOpen userId="u1" onClose={() => {}} />);
  await waitFor(() => expect(called('get_backup_key_status')).toBeGreaterThan(0));
  fireEvent.click(screen.getByText('☁ Backup'));
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
};
// The key window opened again once a key has been set: from Storage, as the backend now has it.
const openPassphrasePartAgain = async (key) => {
  app.get_backup_key_status = { key, acknowledged: true };
  fireEvent.click(screen.getByText(/^Storage/));
  press('show the key');
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
};

test('"Suggest one" shows five words in plain text, "Another" changes them, "Use it" fills both boxes', async () => {
  await openPassphrasePart();
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument();

  press('Suggest one');
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(shown().textContent.split(' ')).toHaveLength(5);
  expect(screen.getByText(WRITE_IT_DOWN)).toBeInTheDocument();
  // On a device being set up again the old sentence is the one wanted: said with the offer.
  expect(screen.getByText(NEW_WORDS)).toBeInTheDocument();
  // The link has made way for the words, and nothing was typed for the person.
  expect(screen.queryByRole('button', { name: 'Suggest one' })).not.toBeInTheDocument();
  expect(first()).toHaveValue('');
  expect(second()).toHaveValue('');

  press('Another');
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
  expect(first()).toHaveValue('');

  press('Use it');
  expect(first()).toHaveValue(SECOND);
  expect(second()).toHaveValue(SECOND);
  // The boxes go on hiding what they hold; the words stay on show to be copied down.
  expect(first()).toHaveAttribute('type', 'password');
  expect(second()).toHaveAttribute('type', 'password');
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
  expect(screen.getByText(WRITE_IT_DOWN)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Set Passphrase' })).toBeEnabled();
  // Asked for twice, each time with nothing said: five words from the system's random source.
  expect(mockSuggest.mock.calls).toEqual([[], []]);
  expect(called('derive_key_from_passphrase')).toBe(0);
});

test('"Another" after "Use it" empties the boxes, so they never hold words that are no longer on show', async () => {
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  expect(first()).toHaveValue(FIRST);
  expect(second()).toHaveValue(FIRST);

  press('Another');
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
  expect(first()).toHaveValue('');
  expect(second()).toHaveValue('');
  expect(screen.getByRole('button', { name: 'Set Passphrase' })).toBeDisabled();

  press('Use it');
  expect(first()).toHaveValue(SECOND);
  expect(second()).toHaveValue(SECOND);
});

test('a box typed in by hand works as before', async () => {
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  type(second(), 'a sentence of my own');
  expect(first()).toHaveValue(FIRST);
  expect(second()).toHaveValue('a sentence of my own');
  // Two boxes that differ are turned down by Set Passphrase, as they always were.
  press('Set Passphrase');
  expect(screen.getByText('Passphrases do not match.')).toBeInTheDocument();
  expect(called('derive_key_from_passphrase')).toBe(0);
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);

  // A passphrase of the person's own is set as before. The suggested words leave the screen:
  // after Set Passphrase the only words to write down are ones that were set.
  type(first(), 'a sentence of my own');
  press('Set Passphrase');
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(mockInvoke).toHaveBeenCalledWith('derive_key_from_passphrase', { passphrase: 'a sentence of my own' });
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeInTheDocument();
});

// The boxes hide what they hold. A sentence typed before the words were asked for must not
// be what Set Passphrase takes while the words on show are the ones being written down.
test('"Suggest one" and "Another" empty both boxes, also ones typed in by hand', async () => {
  await openPassphrasePart();
  type(first(), 'a sentence of my own');
  type(second(), 'a sentence of my own');
  expect(screen.getByRole('button', { name: 'Set Passphrase' })).toBeEnabled();

  press('Suggest one');
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(first()).toHaveValue('');
  expect(second()).toHaveValue('');
  expect(screen.getByRole('button', { name: 'Set Passphrase' })).toBeDisabled();

  type(first(), 'a sentence of my own');
  type(second(), 'another sentence');
  press('Set Passphrase');
  expect(screen.getByText('Passphrases do not match.')).toBeInTheDocument();
  press('Another');
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
  expect(first()).toHaveValue('');
  expect(second()).toHaveValue('');
  expect(screen.queryByText('Passphrases do not match.')).not.toBeInTheDocument();
  expect(called('derive_key_from_passphrase')).toBe(0);
});

// The how-to above the boxes says "type it twice below": a person may type the suggested
// words rather than press "Use it".
test('the suggested words typed by hand, letter for letter, count as the suggestion', async () => {
  await openPassphrasePart();
  press('Suggest one');
  type(first(), FIRST);
  type(second(), FIRST);
  press('Set Passphrase');
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(screen.getByText(WRITE_IT_DOWN)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();
});

// A passphrase is used exactly as it was typed, so words typed with any difference are
// another passphrase than the one on show.
test('the suggested words typed with a difference are not the suggestion: it leaves the screen', async () => {
  await openPassphrasePart();
  press('Suggest one');
  type(first(), 'Apple river tiger cloud lemon');
  type(second(), 'Apple river tiger cloud lemon');
  press('Set Passphrase');
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(mockInvoke).toHaveBeenCalledWith('derive_key_from_passphrase', { passphrase: 'Apple river tiger cloud lemon' });
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument();
});

test('Tab still goes from the first box to the second: the links are not stops in between', async () => {
  await openPassphrasePart();
  first().focus();
  userEvent.tab();
  expect(second()).toHaveFocus();
  // An ordinary button is a stop: the next one is Back, Set Passphrase being off while the boxes are empty.
  userEvent.tab();
  expect(screen.getByRole('button', { name: '← Back' })).toHaveFocus();

  press('Suggest one');
  first().focus();
  userEvent.tab();
  expect(second()).toHaveFocus();
  userEvent.tab({ shift: true });
  expect(first()).toHaveFocus();
});

test('once the suggested words are the passphrase they stay on show, and cannot be swapped for others', async () => {
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(mockInvoke).toHaveBeenCalledWith('derive_key_from_passphrase', { passphrase: FIRST });
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(screen.getByText(WRITE_IT_DOWN)).toBeInTheDocument();
  // They are the passphrase now: the line about typing an older one instead has gone.
  expect(screen.queryByText(NEW_WORDS)).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Use it' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();

  // Back to the long key and in again: the words that were set are still there to copy down.
  press('← Back');
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();

  // A different passphrase set by hand: those words are not the passphrase any more, and go.
  type(first(), 'a sentence of my own');
  type(second(), 'a sentence of my own');
  app.derive_key_from_passphrase = 'e'.repeat(64);
  press('Set Passphrase');
  await screen.findByRole('button', { name: 'Suggest one' });
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
});

// "I have a saved key" puts another key in force without a passphrase being set.
test('words that were set leave the screen while another key is in force', async () => {
  app.use_saved_backup_key = ({ key }) => key;
  const useSavedKey = async (key) => {
    press('← Back');
    press(/I have a saved key/);
    type(screen.getByLabelText('Your saved backup key'), key);
    press('Use this key');
    await screen.findByText(/This device now uses your saved key/);
    press('← Back');
    press(/Use passphrase instead/);
  };
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);

  // Another key in force: the words are not this device's passphrase now, and the line
  // under them would still say to write them down.
  await useSavedKey('a'.repeat(64));
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeInTheDocument();

  // Their own key in force again: they are the passphrase again.
  await useSavedKey(KEY);
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();

  // Words asked for under another key are an offer, and stay one whatever key comes next:
  // they never made the first words' key.
  await useSavedKey('a'.repeat(64));
  press('Suggest one');
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
  await useSavedKey(KEY);
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
  expect(screen.getByRole('button', { name: 'Use it' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Another' })).toBeInTheDocument();
});

// Making a key takes a second or more. Words swapped or put in the boxes in that time
// would be other words than the ones the key is being made from.
test('the links wait while a key is being made', async () => {
  let made;
  app.derive_key_from_passphrase = () => new Promise((resolve) => { made = resolve; });
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByText('Deriving key…');
  expect(screen.getByRole('button', { name: 'Use it' })).toBeDisabled();
  expect(screen.getByRole('button', { name: 'Another' })).toBeDisabled();
  press('Another');
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(mockSuggest).toHaveBeenCalledTimes(1);

  made(KEY);
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(first()).toHaveValue(FIRST);
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();
});

test('"Suggest one" waits too while a passphrase typed by hand is being set', async () => {
  let made;
  app.derive_key_from_passphrase = () => new Promise((resolve) => { made = resolve; });
  await openPassphrasePart();
  type(first(), 'a sentence of my own');
  type(second(), 'a sentence of my own');
  press('Set Passphrase');
  await screen.findByText('Deriving key…');
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeDisabled();
  press('Suggest one');
  expect(mockSuggest).not.toHaveBeenCalled();

  made(KEY);
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeEnabled();
  press('Suggest one');
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
});

// Cancel does not stop a key on its way, so the wait is not over when the window closes.
test('the links still wait in a window closed and opened again while the key is on its way', async () => {
  let made;
  app.derive_key_from_passphrase = () => new Promise((resolve) => { made = resolve; });
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByText('Deriving key…');
  fireEvent.click(screen.getByText('Cancel'));

  await openPassphrasePartAgain('k'.repeat(64));
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeDisabled();
  press('Suggest one');
  expect(mockSuggest).toHaveBeenCalledTimes(1);

  made(KEY);
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();
});

test('Set Passphrase pressed twice: the links wait until both keys are made', async () => {
  const waiting = [];
  app.derive_key_from_passphrase = () => new Promise((resolve) => { waiting.push(resolve); });
  await openPassphrasePart();
  type(first(), 'a sentence of my own');
  type(second(), 'a sentence of my own');
  press('Set Passphrase');
  press('Set Passphrase');
  await waitFor(() => expect(waiting).toHaveLength(2));
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeDisabled();

  waiting[0](KEY);
  await screen.findByRole('button', { name: /I've saved my key/ });
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeDisabled();

  waiting[1](KEY);
  await waitFor(() => expect(screen.getByRole('button', { name: 'Suggest one' })).toBeEnabled());
});

test('a passphrase the service turns down leaves the suggestion as it was', async () => {
  app.derive_key_from_passphrase = new Error('That passphrase does not open your stored backup.');
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByText('That passphrase does not open your stored backup.');
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(first()).toHaveValue(FIRST);
  expect(screen.getByRole('button', { name: 'Use it' })).toBeEnabled();
  expect(screen.getByRole('button', { name: 'Another' })).toBeEnabled();
  // Like typing in a box, "Use it" takes the line about the last try away.
  press('Use it');
  expect(screen.queryByText('That passphrase does not open your stored backup.')).not.toBeInTheDocument();
});

// Cancel does not stop a key that is already being made (it never did): the key is set all
// the same. The words it was made from must not be lost with the window.
test('Cancel pressed while the key is being made: the words that made it are on show the next time', async () => {
  let made;
  app.derive_key_from_passphrase = () => new Promise((resolve) => { made = resolve; });
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByText('Deriving key…');
  fireEvent.click(screen.getByText('Cancel'));
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  made(KEY);

  await openPassphrasePartAgain(KEY);
  expect(shown()).toHaveTextContent(/^apple river tiger cloud lemon$/);
  expect(screen.getByText(WRITE_IT_DOWN)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Another' })).not.toBeInTheDocument();
  expect(first()).toHaveValue('');
});

// Closed once the words were set and seen as set, the window forgets them like anything typed.
test('Cancel after the words were set forgets them', async () => {
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  await screen.findByRole('button', { name: /I've saved my key/ });
  fireEvent.click(screen.getByText('Cancel'));

  await openPassphrasePartAgain(KEY);
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeEnabled();
});

test('"I\'ve saved my key" closes the window and forgets the words', async () => {
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  press('Set Passphrase');
  fireEvent.click(await screen.findByRole('button', { name: /I've saved my key/ }));
  await waitFor(() => expect(called('acknowledge_backup_key')).toBe(1));
  await waitFor(() => expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument());

  await openPassphrasePartAgain(KEY);
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Suggest one' })).toBeInTheDocument();
});

test('closing the key window forgets a suggestion that was only an offer', async () => {
  await openPassphrasePart();
  press('Suggest one');
  press('Use it');
  fireEvent.click(screen.getByText('Cancel'));
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();

  fireEvent.click(screen.getByText('☁ Backup'));
  fireEvent.click(await screen.findByRole('button', { name: /Use passphrase instead/ }));
  expect(screen.queryByTestId('passphrase-suggestion')).not.toBeInTheDocument();
  expect(screen.queryByText(WRITE_IT_DOWN)).not.toBeInTheDocument();
  expect(first()).toHaveValue('');
  expect(second()).toHaveValue('');
  press('Suggest one');
  expect(shown()).toHaveTextContent(/^ocean panda robin sugar tulip$/);
});
