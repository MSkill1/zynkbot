/* eslint-disable testing-library/no-node-access, testing-library/no-container */
// (the layout test below reads the style of the page behind the card, which has no role or text)
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import SetupWizard from './SetupWizard';

const mockInvoke = jest.fn();
const mockOpen = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: (...a) => mockOpen(...a) }));

// Through the downloads to the last screen without a model for this device: Continue,
// then Skip (the desktop's choice of models, none chosen).
async function toLastScreen(props = {}) {
  render(<SetupWizard onComplete={props.onComplete || jest.fn()} onAddKey={props.onAddKey} />);
  fireEvent.click(screen.getByText('Continue'));
  fireEvent.click(await screen.findByText(/^Skip/));
  await screen.findByText('Setup complete');
}

beforeEach(() => {
  mockInvoke.mockReset();
  mockOpen.mockReset();
  mockOpen.mockImplementation(() => Promise.resolve());
});

test('the walk checks a pasted key with OpenAI and saves it only when OpenAI accepts it', async () => {
  const onComplete = jest.fn();
  let verdict = () => Promise.reject('OpenAI did not accept this key. Copy it again, whole, from the page where you made it.');
  mockInvoke.mockImplementation((cmd) => {
    if (cmd === 'check_openai_key') return verdict();
    return Promise.resolve();
  });
  await toLastScreen({ onComplete });
  fireEvent.click(screen.getByText('Add a key, step by step'));

  // The steps open OpenAI's own pages.
  fireEvent.click(screen.getByText("Open OpenAI's key page"));
  expect(mockOpen).toHaveBeenCalledWith('https://platform.openai.com/api-keys');

  // Nothing pasted: nothing is asked of OpenAI.
  fireEvent.click(screen.getByText('Check and save'));
  expect(await screen.findByText('Paste the key first.')).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('check_openai_key', expect.anything());

  // A key OpenAI refuses: the sentence is shown and nothing is saved.
  fireEvent.change(screen.getByLabelText('OpenAI key'), { target: { value: '  sk-wrong  ' } });
  fireEvent.click(screen.getByText('Check and save'));
  expect(await screen.findByText(/did not accept this key/)).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith('check_openai_key', { value: 'sk-wrong' });
  expect(mockInvoke).not.toHaveBeenCalledWith('set_api_key', expect.anything());

  // A key that works: saved, said so, and the box is emptied.
  verdict = () => Promise.resolve('ok');
  fireEvent.change(screen.getByLabelText('OpenAI key'), { target: { value: 'sk-right' } });
  fireEvent.click(screen.getByText('Check and save'));
  expect(await screen.findByText(/The key works/)).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith('set_api_key', { key: 'OPENAI_API_KEY', value: 'sk-right' });
  expect(screen.queryByLabelText('OpenAI key')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('Launch Zynkbot'));
  expect(onComplete).toHaveBeenCalled();
});

test('a right key on an account with no credit is saved, and the person is sent to add credit', async () => {
  mockInvoke.mockImplementation((cmd) => Promise.resolve(cmd === 'check_openai_key' ? 'no_credit' : undefined));
  await toLastScreen();
  fireEvent.click(screen.getByText('Add a key, step by step'));
  fireEvent.change(screen.getByLabelText('OpenAI key'), { target: { value: 'sk-empty-account' } });
  fireEvent.click(screen.getByText('Check and save'));
  expect(await screen.findByText(/has no credit\s+yet/)).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith('set_api_key', { key: 'OPENAI_API_KEY', value: 'sk-empty-account' });
  fireEvent.click(screen.getByText("Open OpenAI's billing page"));
  expect(mockOpen).toHaveBeenCalledWith('https://platform.openai.com/settings/organization/billing/overview');
});

test('someone who has a key already goes to the Current Model page, and nobody has to add one', async () => {
  const onComplete = jest.fn();
  const onAddKey = jest.fn();
  mockInvoke.mockResolvedValue(undefined);
  await toLastScreen({ onComplete, onAddKey });
  fireEvent.click(screen.getByText('I have a key already'));
  expect(onAddKey).toHaveBeenCalled();
  fireEvent.click(screen.getByText('Launch without a key'));
  await waitFor(() => expect(onComplete).toHaveBeenCalled());
});

// A window shorter than the card: the page must scroll, or the buttons at the bottom of the
// model list cannot be reached (seen 2026-12-16 at a height of 640: no title, no Download,
// no Skip, and the wheel did nothing).
test('every setup screen scrolls when the window is shorter than its card', async () => {
  mockInvoke.mockImplementation(() => Promise.resolve());
  const { container } = render(<SetupWizard onComplete={jest.fn()} />);
  const check = () => {
    const overlay = container.querySelector('[data-modal]');
    expect(overlay.style.overflowY).toBe('auto');
    expect(overlay.style.alignItems).toBe('');
    expect(overlay.firstElementChild.style.margin).toBe('auto');
  };
  check();
  fireEvent.click(screen.getByText('Continue'));
  await screen.findByText(/Choose a local model/);
  check();
  fireEvent.click(screen.getByText(/^Skip/));
  await screen.findByText('Setup complete');
  check();
});

// The range of sizes is read from the list of models, so the sentence cannot go out of date
// when a model is added (both sentences were wrong on 2026-12-16).
test('the sizes the setup screens name are the smallest and largest model in the list', async () => {
  const { SIZE_RANGE } = require('./SetupWizard');
  expect(SIZE_RANGE).toBe('2.4 to 7.1 GB');
  mockInvoke.mockImplementation(() => Promise.resolve());
  render(<SetupWizard onComplete={jest.fn()} />);
  expect(screen.getByText(new RegExp(`\\(${SIZE_RANGE.replace('.', '\\.')} each\\)`))).toBeInTheDocument();
  fireEvent.click(screen.getByText('Continue'));
  expect(await screen.findByText(new RegExp(`${SIZE_RANGE.replace('.', '\\.')} each\\.`))).toBeInTheDocument();
});

// Matt, 2026-12-26: "go ahead and tick the Zynkbot model from the start". On a computer the
// choice of models opens with the Zynkbot model's box ticked, so the main button downloads
// it and Skip stands beside it.
test('the choice of models opens with the Zynkbot model ticked', async () => {
  render(<SetupWizard onComplete={jest.fn()} />);
  fireEvent.click(screen.getByText('Continue'));
  await screen.findByText('Choose a local model (optional)');
  const boxes = screen.getAllByRole('checkbox');
  expect(boxes[0].checked).toBe(true);
  expect(boxes.slice(1).every((b) => !b.checked)).toBe(true);
  expect(screen.getByText('Download 1 model')).toBeTruthy();
  expect(screen.getByText('Skip')).toBeTruthy();
  fireEvent.click(boxes[0]);
  expect(screen.getByText('Skip — use API key instead')).toBeTruthy();
});

