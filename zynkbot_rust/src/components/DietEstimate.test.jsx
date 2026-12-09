import React from 'react';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import DietEstimate, { ASK_EVENT } from './DietEstimate';

const EST = { id: 7, food: 'meat loaf', amount: '1 slice', numbers: { kcal: 220, protein: 16, fat: 14, carbs: 7, fiber: 0.5 }, basis: 'one slice, about 100 g', model: 'Claude' };
const mockInvoke = jest.fn();
const mockEmit = jest.fn();
const mockHeard = {};
let estimate;
beforeEach(() => {
  estimate = async () => EST;
  mockEmit.mockImplementation(async () => {});
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'diet_estimate') return estimate(args);
    if (cmd === 'diet_update') return {};
    throw new Error('unexpected ' + cmd);
  });
});
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/api/event', () => ({
  listen: async (name, fn) => { mockHeard[name] = fn; return () => { delete mockHeard[name]; }; },
  emit: (...a) => mockEmit(...a),
}));

const wanted = async () => {
  await waitFor(() => expect(mockHeard['diet-estimate-wanted']).toBeTruthy());
  await act(async () => { await mockHeard['diet-estimate-wanted']({ payload: { id: 7, food: 'meat loaf', amount: '1 slice' } }); });
};

test('a dish logged with no numbers is estimated by the chosen cloud model, and counted only when approved', async () => {
  const notify = jest.fn();
  render(<DietEstimate on backend="anthropic" notify={notify} />);
  await wanted();
  expect(mockInvoke).toHaveBeenCalledWith('diet_estimate', { memoryId: 7, backend: 'anthropic', any: false });
  expect(await screen.findByText('An estimate for meat loaf')).toBeInTheDocument();
  expect(screen.getByText('220 kcal')).toBeInTheDocument();
  expect(screen.getByText(/Carbs 7 g · Fiber 0.5 g · Protein 16 g · Fat 14 g/)).toBeInTheDocument();
  expect(screen.getByText(/Claude assumed: one slice, about 100 g\./)).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_update', expect.anything());
  fireEvent.click(screen.getByText('Use these numbers'));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_update', { memoryId: 7, change: { kcal: 220, protein: 16, fat: 14, carbs: 7, fiber: 0.5 } }));
  await waitFor(() => expect(screen.queryByText('An estimate for meat loaf')).not.toBeInTheDocument());
  expect(mockEmit).toHaveBeenCalledWith('kit-items-changed', { kits: ['diet'] });
  // The same entry is not asked about a second time.
  await wanted();
  expect(mockInvoke.mock.calls.filter((c) => c[0] === 'diet_estimate')).toHaveLength(1);
});

test('No thanks saves nothing', async () => {
  render(<DietEstimate on backend="anthropic" />);
  await wanted();
  fireEvent.click(await screen.findByText('No thanks'));
  await waitFor(() => expect(screen.queryByText('An estimate for meat loaf')).not.toBeInTheDocument());
  expect(mockInvoke).not.toHaveBeenCalledWith('diet_update', expect.anything());
});

test('no estimate, no pop-up and no notice; the button in the food log asks any cloud model and says when there is none', async () => {
  const notify = jest.fn();
  estimate = async () => { throw new Error('No cloud model is set up to ask.'); };
  render(<DietEstimate on backend="/models/Sophro.gguf" notify={notify} />);
  await wanted();
  expect(mockInvoke).toHaveBeenCalledWith('diet_estimate', { memoryId: 7, backend: '/models/Sophro.gguf', any: false });
  expect(screen.queryByText('An estimate for meat loaf')).not.toBeInTheDocument();
  expect(notify).not.toHaveBeenCalled();
  await act(async () => { window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail: { id: 7, food: 'meat loaf', amount: '1 slice' } })); });
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('diet_estimate', { memoryId: 7, backend: '/models/Sophro.gguf', any: true }));
  await waitFor(() => expect(notify).toHaveBeenCalledWith(expect.stringMatching(/^No estimate: /)));
});

test('an entry the table guessed at shows the guess beside the estimate', async () => {
  estimate = async () => ({ ...EST, counted_as: 'Meatloaf, vegetarian', counted_kcal: 197 });
  render(<DietEstimate on backend="anthropic" />);
  await act(async () => { window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail: { id: 7, food: 'meat loaf', amount: '1 slice' } })); });
  expect(await screen.findByText(/it counted it as "Meatloaf, vegetarian", 197 kcal\. Claude says this instead\./)).toBeInTheDocument();
  expect(screen.getByText('220 kcal')).toBeInTheDocument();
});

test('nothing is listened for while the Diet snap-in is off', async () => {
  render(<DietEstimate on={false} backend="anthropic" />);
  await act(async () => { window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail: { id: 7, food: 'meat loaf', amount: '' } })); });
  expect(mockInvoke).not.toHaveBeenCalled();
});
