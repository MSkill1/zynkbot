import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import SnapInPlans from './SnapInPlans';

test('the Therapist row says a demo is inside, and opens it from its own description', () => {
  const onTrySample = jest.fn();
  render(<SnapInPlans group="professional" onTrySample={onTrySample} />);
  expect(screen.getByText('Planned · a working demo is inside')).toBeInTheDocument();
  expect(screen.queryByText('Demo: try the therapist journal')).toBeNull();
  fireEvent.click(screen.getByText('Therapist'));
  fireEvent.click(screen.getByText('Demo: try the therapist journal'));
  expect(onTrySample).toHaveBeenCalledTimes(1);
  // Opening the demo does not fold the row back up.
  expect(screen.getByText('Demo: try the therapist journal')).toBeInTheDocument();
  // No other row offers a demo.
  fireEvent.click(screen.getByText('Legal'));
  expect(screen.queryByText('Demo: try the therapist journal')).toBeNull();
});

test('the personal plans have no demo, and Looking Back says what it is for', () => {
  render(<SnapInPlans group="personal" />);
  expect(screen.queryByText(/demo/i)).toBeNull();
  fireEvent.click(screen.getByText('Looking Back'));
  expect(screen.getByText(/how your views, your habits and your life have changed/)).toBeInTheDocument();
});
