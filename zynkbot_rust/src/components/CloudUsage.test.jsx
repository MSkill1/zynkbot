import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import CloudUsage, { shortCount, money } from './CloudUsage';

const mockInvoke = jest.fn();
const mockOpen = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: (...a) => mockOpen(...a) }));

const row = (over) => ({
  provider: 'anthropic', model: 'claude-sonnet-5', calls: 212, input_tokens: 700000, cache_write_tokens: 40000, cache_read_tokens: 1200000,
  output_tokens: 61300, searches: 0, usd: 1.52, usd_from_provider: false, searches_not_in_usd: false, ...over,
});
const period = (key, rows, over = {}) => ({ key, usd: rows.reduce((s, r) => s + (r.usd || 0), 0), partial: false, rows, ...over });
const REPORT = {
  since: '2026-12-09',
  prices_checked: '2026-12-09',
  today: period('2026-12-20', [row({ calls: 9, usd: 0.21 })]),
  this_month: period('2026-12', [
    row(),
    row({ provider: 'xai', model: 'grok-4.5', calls: 14, input_tokens: 30000, cache_write_tokens: 0, cache_read_tokens: 0, output_tokens: 950, searches: 3, usd: 0.11, usd_from_provider: true }),
  ]),
  last_month: period('2026-11', []),
};

beforeEach(() => { mockInvoke.mockReset(); mockOpen.mockReset(); });

test('counts are shortened the way they are read aloud', () => {
  expect(shortCount(950)).toBe('950');
  expect(shortCount(61300)).toBe('61k');
  expect(shortCount(999600)).toBe('1M');
  expect(shortCount(1940000)).toBe('1.9M');
});

test('a period is worded by what is known of it', () => {
  expect(money(period('2026-11', []))).toBe('nothing counted');
  expect(money(period('2026-12', [row()]))).toBe('about $1.52');
  expect(money(period('2026-12', [row({ usd: 0.001 })]))).toBe('under 1 cent');
  expect(money(period('2026-12', [row(), row({ model: 'codestral-latest', usd: null })], { partial: true }))).toBe('at least $1.52');
  expect(money(period('2026-12', [row({ model: 'codestral-latest', usd: null })], { partial: true }))).toBe('tokens only, no price here');
});

test('today and this month, then this month by model', async () => {
  mockInvoke.mockResolvedValue(REPORT);
  render(<CloudUsage />);
  expect(await screen.findByText('What you have used')).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith('get_cloud_usage');
  expect(screen.getByText(/On this device, counted since .*2026/)).toBeInTheDocument();
  expect(screen.getByText('about $0.21')).toBeInTheDocument();
  expect(screen.getByText('about $1.63')).toBeInTheDocument();
  // Counting began this month, so there is no line for last month to say nothing in.
  expect(screen.queryByText('November')).toBeNull();
  expect(screen.queryByText('nothing counted')).toBeNull();
  // The model's line: every token sent, with how many of them were read from the cache.
  expect(screen.getByText('claude-sonnet-5')).toBeInTheDocument();
  expect(screen.getByText('1.9M')).toBeInTheDocument();
  expect(screen.getByText('1.2M at the cache price')).toBeInTheDocument();
  expect(screen.getByText('61k')).toBeInTheDocument();
  expect(screen.getByText('$1.52')).toBeInTheDocument();
  expect(screen.getByText('3 web searches')).toBeInTheDocument();
  expect(screen.getByText(/Grok's are xAI's own/)).toBeInTheDocument();
  // The bill itself: a link for each provider that was used, and no other.
  fireEvent.click(screen.getByRole('button', { name: 'Claude' }));
  expect(mockOpen).toHaveBeenCalledWith('https://console.anthropic.com/settings/billing');
  expect(screen.getByRole('button', { name: 'Grok' })).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'GPT' })).toBeNull();
});

test('last month has its line once this device was counting then', async () => {
  mockInvoke.mockResolvedValue({ ...REPORT, since: '2026-11-28', last_month: period('2026-11', [row({ calls: 30, usd: 0.4 })]) });
  render(<CloudUsage />);
  expect(await screen.findByText('November')).toBeInTheDocument();
  expect(screen.getByText('about $0.40')).toBeInTheDocument();
});

test('a month in which nothing was used says so', async () => {
  mockInvoke.mockResolvedValue({ ...REPORT, since: '2026-10-02' });
  render(<CloudUsage />);
  expect(await screen.findByText('November')).toBeInTheDocument();
  expect(screen.getByText('nothing counted')).toBeInTheDocument();
});

test('a model with no price is shown in tokens, and searches outside the figure are said', async () => {
  mockInvoke.mockResolvedValue({
    ...REPORT,
    this_month: period('2026-12', [
      row({ provider: 'mistral', model: 'mistral-small-latest', usd: 0.02, searches: 1, searches_not_in_usd: true }),
      row({ provider: 'mistral', model: 'codestral-latest', usd: null }),
    ], { partial: true }),
  });
  render(<CloudUsage />);
  expect(await screen.findByText('at least $0.02')).toBeInTheDocument();
  expect(screen.getByText('1 web search, billed on top')).toBeInTheDocument();
  expect(screen.getByText('no price here')).toBeInTheDocument();
});

test('before anything is counted it says so, and a failed read shows nothing', async () => {
  mockInvoke.mockResolvedValue({ ...REPORT, since: null, today: period('2026-12-20', []), this_month: period('2026-12', []) });
  const { unmount } = render(<CloudUsage />);
  expect(await screen.findByText(/Nothing counted yet/)).toBeInTheDocument();
  unmount();
  mockInvoke.mockRejectedValue('Database error');
  const { container } = render(<CloudUsage />);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledTimes(2));
  expect(container).toBeEmptyDOMElement();
});
