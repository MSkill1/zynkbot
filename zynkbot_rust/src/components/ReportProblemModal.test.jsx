import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import ReportProblemModal, { SECURITY_MARK } from './ReportProblemModal';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));

const REPORT = 'Zynkbot 0.9.7\nthe report as built';
function answers(canSend, send = () => Promise.resolve()) {
  mockInvoke.mockImplementation((cmd, args) => {
    if (cmd === 'problem_report_can_send') return Promise.resolve(canSend);
    if (cmd === 'build_problem_report') return Promise.resolve(REPORT);
    if (cmd === 'send_problem_report') return send(args);
    if (cmd === 'save_problem_report') return Promise.resolve({ path: '/reports/' + args.fileName, folder: '' });
    return Promise.resolve();
  });
}
const sends = () => mockInvoke.mock.calls.filter(c => c[0] === 'send_problem_report');

beforeEach(() => mockInvoke.mockReset());

test('while the service has no address nothing can be sent from the window, and it says so', async () => {
  answers(false);
  render(<ReportProblemModal isOpen onClose={() => {}} />);
  expect(await screen.findByText(/Nothing is sent anywhere/)).toBeInTheDocument();
  fireEvent.click(screen.getByText(/Build report/));
  await screen.findByDisplayValue(/the report as built/);
  expect(screen.queryByText('Send to ContainAI')).not.toBeInTheDocument();
  expect(sends()).toHaveLength(0);
});

test('Send to ContainAI sends the report shown and the address typed, only when pressed', async () => {
  answers(true);
  render(<ReportProblemModal isOpen onClose={() => {}} />);
  expect(await screen.findByText(/Nothing is sent unless you press Send/)).toBeInTheDocument();
  // No report yet: no Send button.
  expect(screen.queryByText('Send to ContainAI')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText(/Build report/));
  await screen.findByDisplayValue(/the report as built/);
  // Building sends nothing.
  expect(sends()).toHaveLength(0);
  fireEvent.change(screen.getByLabelText(/if you want an answer/), { target: { value: ' sam@example.com ' } });
  fireEvent.click(screen.getByText('Send to ContainAI'));
  expect(await screen.findByText(/Sent to ContainAI\. Thank you\. An answer will come/)).toBeInTheDocument();
  expect(sends()).toEqual([['send_problem_report', { report: REPORT, contact: 'sam@example.com' }]]);
  // Sent once: the button is gone.
  expect(screen.queryByText('Send to ContainAI')).not.toBeInTheDocument();
});

test('with the box left empty no address goes, and a refusal is shown with the report still there to save', async () => {
  let refuse = true;
  answers(true, () => (refuse ? Promise.reject('ContainAI could not be reached.') : Promise.resolve()));
  render(<ReportProblemModal isOpen onClose={() => {}} />);
  await screen.findByText(/Nothing is sent unless you press Send/);
  fireEvent.click(screen.getByText(/Build report/));
  await screen.findByDisplayValue(/the report as built/);
  fireEvent.click(screen.getByText('Send to ContainAI'));
  expect(await screen.findByText('ContainAI could not be reached.')).toBeInTheDocument();
  expect(sends()[0][1]).toEqual({ report: REPORT, contact: null });
  expect(screen.getByText(/Save as a file/)).toBeInTheDocument();
  refuse = false;
  fireEvent.click(screen.getByText('Send to ContainAI'));
  expect(await screen.findByText('Sent to ContainAI. Thank you.')).toBeInTheDocument();
});

test('"This is a security problem": the report says so first, Send carries the mark, and the public issues button is gone', async () => {
  answers(true);
  render(<ReportProblemModal isOpen onClose={() => {}} />);
  await screen.findByText(/Nothing is sent unless you press Send/);
  // Unchecked: the way to the public issues is offered, and nothing speaks of security.
  expect(screen.getByText('Open GitHub issues')).toBeInTheDocument();
  expect(screen.queryByRole('note')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText(/Build report/));
  const box = await screen.findByDisplayValue(/the report as built/);
  expect(box.value).toBe(REPORT);
  // Checked after the report was built: the report shown changes at once.
  fireEvent.click(screen.getByLabelText('This is a security problem'));
  expect(box.value).toBe(SECURITY_MARK + REPORT);
  expect(screen.queryByText('Open GitHub issues')).not.toBeInTheDocument();
  expect(screen.getByRole('note')).toHaveTextContent(/does not belong in a public GitHub issue.*Send to ContainAI/);
  // Checking the box sends nothing by itself.
  expect(sends()).toHaveLength(0);
  fireEvent.click(screen.getByRole('button', { name: 'Send to ContainAI' }));
  expect(await screen.findByText('Sent to ContainAI. Thank you.')).toBeInTheDocument();
  expect(sends()).toEqual([['send_problem_report', { report: SECURITY_MARK + REPORT, contact: null, security: true }]]);
});

test('a security report saved as a file carries the mark too, and clearing the box takes it away', async () => {
  answers(false);
  render(<ReportProblemModal isOpen onClose={() => {}} />);
  await screen.findByText(/Nothing is sent anywhere/);
  fireEvent.click(screen.getByLabelText('This is a security problem'));
  // Where nothing can be sent from the window, it says to send the file privately.
  expect(screen.getByRole('note')).toHaveTextContent(/save it as a file, and send it privately/);
  fireEvent.click(screen.getByText(/Build report/));
  await screen.findByDisplayValue(/the report as built/);
  fireEvent.click(screen.getByText(/Save as a file/));
  await screen.findByText(/Saved as/);
  const saves = () => mockInvoke.mock.calls.filter(c => c[0] === 'save_problem_report');
  expect(saves()[0][1].text).toBe(SECURITY_MARK + REPORT);
  fireEvent.click(screen.getByLabelText('This is a security problem'));
  fireEvent.click(screen.getByText(/Save as a file/));
  await screen.findByText(/Saved as/);
  expect(saves()[1][1].text).toBe(REPORT);
  expect(screen.getByText('Open GitHub issues')).toBeInTheDocument();
});
