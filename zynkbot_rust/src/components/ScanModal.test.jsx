import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import ScanModal from './ScanModal';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('./ControlsPage', () => ({ children, title }) => {
  const R = require('react');
  return R.createElement('div', null, R.createElement('h1', null, title), children);
});

const nuts = { code: '029000020771', from: 'online', name: 'Planters, deluxe mixed nuts', brand: 'Planters',
  product: { code: '0029000020771', name: 'Planters, deluxe mixed nuts', brand: 'Planters', serving: '22 pieces (28 g)', serving_g: 28, per100: { kcal: 607.1, protein: 17.9, fat: 50, carbs: 25, fiber: 7.1 } } };
let answers;
beforeEach(() => {
  answers = { '029000020771': nuts };
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === 'scan_lookup') return answers[args.code] || { code: args.code, from: 'none', name: '', brand: '', product: null };
    if (cmd === 'scan_remember') { answers[args.code] = { code: args.code, from: 'yours', name: args.name, brand: '', product: null }; return null; }
    if (cmd === 'kit_add_item') return 1;
    if (cmd === 'scan_to_kitchen') return `In your kitchen now: ${args.name} in your cupboard.`;
    if (cmd === 'diet_log_product') return { food: 'Planters, deluxe mixed nuts', amount: '2', numbers: { kcal: 340 } };
    throw new Error('unexpected ' + cmd);
  });
  delete window.AndroidBarcode;
});

test('on the phone a scanned food shows its serving and goes on the Grocery list or in the Food log', async () => {
  window.AndroidBarcode = { scan: () => setTimeout(() => window.__scanResolve('029000020771'), 0) };
  render(<ScanModal userId="u" groceryOn dietOn onClose={() => {}} />);
  fireEvent.click(screen.getByRole('button', { name: /Scan a barcode/ }));
  await screen.findByText('Barcode 029000020771');
  expect(screen.getByText(/One serving, 22 pieces \(28 g\): 170 kcal, 7 g carbs, 2 g fiber, 5 g protein, 14 g fat/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('Add to the Grocery list'));
  await screen.findByText('Planters, deluxe mixed nuts is on your Grocery list.');
  expect(mockInvoke).toHaveBeenCalledWith('kit_add_item', { kitId: 'grocery', userId: 'u', name: 'Planters, deluxe mixed nuts', section: null, quantity: null });
  expect(mockInvoke).not.toHaveBeenCalledWith('scan_remember', expect.anything());   // the lookup's own name is not kept

  fireEvent.click(screen.getByRole('button', { name: /Scan a barcode/ }));
  fireEvent.change(await screen.findByLabelText('How much you ate'), { target: { value: '2' } });
  fireEvent.click(screen.getByText('Add to the Food log'));
  await screen.findByText('Logged 2 Planters, deluxe mixed nuts: 340 kcal.');
  expect(mockInvoke).toHaveBeenCalledWith('diet_log_product', { userId: 'u', product: nuts.product, amount: '2', meal: null, day: null });
});

test('a barcode nobody has is named once, and the next time it is answered from the device', async () => {
  render(<ScanModal userId="u" groceryOn onClose={() => {}} />);
  expect(screen.queryByRole('button', { name: /Scan a barcode/ })).not.toBeInTheDocument();   // no camera on a computer
  const box = screen.getByLabelText('The number under a barcode');
  fireEvent.change(box, { target: { value: '0 37000 13878 5' } });
  fireEvent.click(screen.getByText('Look up'));
  await screen.findByText(/Open Food Facts does not have this barcode/);
  expect(screen.queryByLabelText('How much you ate')).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('What to call it'), { target: { value: 'dish soap' } });
  fireEvent.click(screen.getByText('Add to the Grocery list'));
  await screen.findByText('dish soap is on your Grocery list.');
  expect(mockInvoke).toHaveBeenCalledWith('scan_remember', { userId: 'u', code: '037000138785', name: 'dish soap' });

  fireEvent.change(box, { target: { value: '037000138785' } });
  fireEvent.keyDown(box, { key: 'Enter' });
  await screen.findByText('You named this one before. Nothing was looked up.');
  expect(screen.getByLabelText('What to call it')).toHaveValue('dish soap');
});

test('without the Grocery kit a name can still be kept, and a wrong number is refused before anything is sent', async () => {
  const notify = jest.fn();
  render(<ScanModal userId="u" notify={notify} onClose={() => {}} />);
  fireEvent.change(screen.getByLabelText('The number under a barcode'), { target: { value: '12ab' } });
  fireEvent.click(screen.getByText('Look up'));
  expect(notify).toHaveBeenCalledWith('The number under a barcode has 8 to 14 digits.');
  expect(mockInvoke).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText('The number under a barcode'), { target: { value: '037000138785' } });
  fireEvent.click(screen.getByText('Look up'));
  fireEvent.change(await screen.findByLabelText('What to call it'), { target: { value: 'dish soap' } });
  expect(screen.queryByText('Add to the Grocery list')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('Keep this name'));
  await screen.findByText('Kept: the next scan of this barcode is dish soap.');
  expect(screen.getByText(/A scan sends the barcode number and, as every internet request does,/)).toBeInTheDocument();
});

test('with the Kitchen kit on, a scanned package you already have goes in the kitchen', async () => {
  render(<ScanModal userId="u" groceryOn kitchenOn onClose={() => {}} />);
  fireEvent.change(screen.getByLabelText('The number under a barcode'), { target: { value: '029000020771' } });
  fireEvent.click(screen.getByText('Look up'));
  await screen.findByText('Barcode 029000020771');
  fireEvent.change(screen.getByLabelText('What to call it'), { target: { value: 'mixed nuts' } });
  fireEvent.click(screen.getByText('I have it: add to the Kitchen'));
  await screen.findByText('In your kitchen now: mixed nuts in your cupboard.');
  expect(mockInvoke).toHaveBeenCalledWith('scan_to_kitchen', { name: 'mixed nuts' });
  expect(mockInvoke).not.toHaveBeenCalledWith('kit_add_item', expect.anything());
});

test('without the Kitchen kit there is no Kitchen button', async () => {
  render(<ScanModal userId="u" groceryOn onClose={() => {}} />);
  fireEvent.change(screen.getByLabelText('The number under a barcode'), { target: { value: '029000020771' } });
  fireEvent.click(screen.getByText('Look up'));
  await screen.findByText('Barcode 029000020771');
  expect(screen.queryByText('I have it: add to the Kitchen')).toBeNull();
});
