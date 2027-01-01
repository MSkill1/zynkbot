/* eslint-disable testing-library/no-node-access */
// The page where keys for the cloud models are typed in, kept and sent to the other
// devices had no screen test until 2026-12-21. The backend is stood in for. Every key in
// this file is made up.
import React from 'react';
import { render, screen, fireEvent, waitFor, act, within } from '@testing-library/react';
import '@testing-library/jest-dom';
import APIKeyModal from './APIKeyModal';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
const mockHeard = {};
jest.mock('@tauri-apps/api/event', () => ({ listen: async (name, fn) => { mockHeard[name] = fn; return () => { delete mockHeard[name]; }; } }));
const mockOpenUrl = jest.fn();
jest.mock('@tauri-apps/plugin-opener', () => ({ openUrl: (...a) => mockOpenUrl(...a) }));
const mockConfirm = jest.fn();
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: (...a) => mockConfirm(...a) }));
jest.mock('./Icon', () => () => null);
jest.mock('./CostGuideModal', () => ({ isOpen }) => (isOpen ? <div>the cost guide</div> : null));

const KEY = 'sk-ant-made-up-0123456789abcdef';
let state;
const sent = (cmd) => mockInvoke.mock.calls.filter(c => c[0] === cmd);
const agent = navigator.userAgent;

beforeEach(() => {
  jest.clearAllMocks();
  localStorage.clear();
  Object.keys(mockHeard).forEach(k => delete mockHeard[k]);
  window.alert = jest.fn();
  state = { keys: {}, peers: [], linked: [], models: ['llama3.1:8b', 'mistral:7b'], pushed: { peers: 2 } };
  mockConfirm.mockResolvedValue(true);
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'get_api_keys': return { ...state.keys };
      case 'cloud_model_lists': return state.lists || null;
      case 'set_api_key': state.keys[args.key] = args.value; return null;
      case 'remove_api_key': delete state.keys[args.key]; return null;
      case 'get_zynksync_peers': return state.peers;
      case 'get_linked_devices': return state.linked;
      case 'ollama_status': return null;
      case 'fetch_custom_models': if (state.fetchError) throw state.fetchError; return state.models;
      case 'propagate_api_key': return { peers: 1 };
      case 'propagate_api_keys': return state.pushed;
      default: return null;
    }
  });
});
afterEach(() => { Object.defineProperty(window.navigator, 'userAgent', { value: agent, configurable: true }); });

const open = async (props = {}) => {
  const view = render(<APIKeyModal embedded {...props} />);
  await waitFor(() => expect(sent('get_linked_devices').length).toBeGreaterThan(0));
  await screen.findByText('Anthropic (Claude)');
  return view;
};
const group = (name) => screen.getByText(name).closest('.api-key-item');

test('each company shows whether its key is set, and a stored key stays hidden until asked for', async () => {
  state.keys = { ANTHROPIC_API_KEY: KEY };
  await open();
  expect(await within(group('Anthropic (Claude)')).findByText(/Configured/)).toBeInTheDocument();
  expect(within(group('OpenAI (GPT)')).getByText(/Not set/)).toBeInTheDocument();
  // Folded on opening: nothing of the key is drawn at all.
  expect(screen.queryByTitle('Show key')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('Anthropic (Claude)'));
  expect(screen.queryByText(KEY)).not.toBeInTheDocument();
  fireEvent.click(screen.getByTitle('Show key'));
  expect(screen.getByText(KEY)).toBeInTheDocument();
  fireEvent.click(screen.getByTitle('Hide key'));
  expect(screen.queryByText(KEY)).not.toBeInTheDocument();
});

test('a typed key is saved without the spaces around it, and with no other device on nothing is asked', async () => {
  const onKeysChanged = jest.fn();
  await open({ onKeysChanged });
  fireEvent.click(screen.getByText('Anthropic (Claude)'));
  fireEvent.click(screen.getByText(/Add Key/));
  const box = screen.getByPlaceholderText('sk-ant-...');
  expect(screen.getByText(/^\s*Save$/).closest('button')).toBeDisabled();
  fireEvent.change(box, { target: { value: `  ${KEY}  ` } });
  fireEvent.click(screen.getByText(/^\s*Save$/));
  await waitFor(() => expect(sent('set_api_key')[0][1]).toEqual({ key: 'ANTHROPIC_API_KEY', value: KEY }));
  expect(await within(group('Anthropic (Claude)')).findByText(/Configured/)).toBeInTheDocument();
  await waitFor(() => expect(onKeysChanged).toHaveBeenCalled());
  expect(mockConfirm).not.toHaveBeenCalled();
  expect(sent('propagate_api_key')).toHaveLength(0);
});

test('with another device on, sending the key to it is asked first: yes sends it, no keeps it here', async () => {
  state.peers = [{ device_id: 'd1', device_name: 'Phone', is_online: true }, { device_id: 'd2', device_name: 'Tablet', is_online: false }];
  await open();
  fireEvent.click(screen.getByText('OpenAI (GPT)'));
  fireEvent.click(screen.getByText(/Add Key/));
  fireEvent.change(screen.getByPlaceholderText('sk-...'), { target: { value: 'sk-made-up-1' } });
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(screen.getByText(/^\s*Save$/));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/Send this key to your 1 other device\?/);
  expect(sent('propagate_api_key')).toHaveLength(0);

  fireEvent.click(screen.getByText(/Edit/));
  fireEvent.change(screen.getByPlaceholderText('sk-...'), { target: { value: 'sk-made-up-2' } });
  fireEvent.click(screen.getByText(/^\s*Save$/));
  await waitFor(() => expect(sent('propagate_api_key')).toHaveLength(1));
  expect(sent('propagate_api_key')[0][1]).toEqual({ key: 'OPENAI_API_KEY', value: 'sk-made-up-2' });
});

test('Remove asks first; yes takes the key off, no leaves it', async () => {
  state.keys = { ANTHROPIC_API_KEY: KEY };
  const onKeysChanged = jest.fn();
  await open({ onKeysChanged });
  fireEvent.click(screen.getByText('Anthropic (Claude)'));
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(await screen.findByText(/Remove/));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/Remove ANTHROPIC_API_KEY\?/);
  expect(sent('remove_api_key')).toHaveLength(0);
  fireEvent.click(screen.getByText(/Remove/));
  await waitFor(() => expect(sent('remove_api_key')[0][1]).toEqual({ key: 'ANTHROPIC_API_KEY' }));
  expect(await within(group('Anthropic (Claude)')).findByText(/Not set/)).toBeInTheDocument();
  expect(onKeysChanged).toHaveBeenCalledTimes(1);
});

test('the links go to the company the group belongs to: the keys page, and the account page once a key is set', async () => {
  state.keys = { OPENAI_API_KEY: 'sk-made-up-1' };
  await open();
  fireEvent.click(screen.getByText('Anthropic (Claude)'));
  fireEvent.click(screen.getByText(/Get API key/));
  expect(mockOpenUrl).toHaveBeenLastCalledWith('https://console.anthropic.com/settings/keys');
  fireEvent.click(screen.getByText('OpenAI (GPT)'));
  fireEvent.click(await screen.findByText(/Open website/));
  expect(mockOpenUrl).toHaveBeenLastCalledWith('https://platform.openai.com/settings/organization/billing/overview');
});

test("each company starts on its newest model, a choice is kept, and a model that left the list is still shown", async () => {
  state.keys = { XAI_MODEL: 'grok-3-retired' };
  await open();
  fireEvent.click(screen.getByText('Anthropic (Claude)'));
  fireEvent.click(screen.getByText('OpenAI (GPT)'));
  fireEvent.click(screen.getByText('xAI (Grok)'));
  const pick = (name) => within(group(name)).getByRole('combobox');
  await waitFor(() => expect(pick('xAI (Grok)')).toHaveValue('grok-3-retired'));
  expect(pick('Anthropic (Claude)')).toHaveValue('claude-sonnet-5-5');
  expect(pick('OpenAI (GPT)')).toHaveValue('gpt-6.2-sol');
  expect(within(group('xAI (Grok)')).getByText('grok-3-retired (no longer in this list)')).toBeInTheDocument();
  fireEvent.change(pick('OpenAI (GPT)'), { target: { value: 'gpt-6.1-terra' } });
  await waitFor(() => expect(sent('set_api_key')[0][1]).toEqual({ key: 'OPENAI_MODEL', value: 'gpt-6.1-terra' }));
  expect(pick('OpenAI (GPT)')).toHaveValue('gpt-6.1-terra');
});

test('web search for a local model: an address without http is refused, a Brave key is saved and an emptied box is cleared', async () => {
  state.keys = { SEARXNG_URL: 'https://search.example.org' };
  const onKeysChanged = jest.fn();
  await open({ onKeysChanged });
  fireEvent.click(screen.getByText('Web search'));
  const address = await screen.findByPlaceholderText(/Search server address/);
  await waitFor(() => expect(address).toHaveValue('https://search.example.org'));
  fireEvent.change(address, { target: { value: 'search.example.org' } });
  fireEvent.click(within(group('Web search')).getByText('Save'));
  expect(await screen.findByText('Failed to save: The search server address must start with http:// or https://')).toBeInTheDocument();
  expect(sent('set_api_key')).toHaveLength(0);
  expect(sent('remove_api_key')).toHaveLength(0);

  fireEvent.change(address, { target: { value: '' } });
  fireEvent.change(screen.getByPlaceholderText(/Brave Search API key/), { target: { value: ' brave-made-up ' } });
  fireEvent.click(within(group('Web search')).getByText('Save'));
  expect(await screen.findByText(/Saved\. Local-model searches use Brave/)).toBeInTheDocument();
  expect(sent('set_api_key')[0][1]).toEqual({ key: 'BRAVE_SEARCH_API_KEY', value: 'brave-made-up' });
  expect(sent('remove_api_key')[0][1]).toEqual({ key: 'SEARXNG_URL' });
  expect(onKeysChanged).toHaveBeenCalled();
});

test('a server of your own: its models are fetched, and saving keeps the address and the model with no key', async () => {
  const onKeysChanged = jest.fn();
  await open({ onKeysChanged });
  fireEvent.click(screen.getByText('Custom / Ollama'));
  const address = await screen.findByPlaceholderText('http://localhost:11434/v1');
  // On a computer with nothing set yet the box starts with Ollama's own address.
  expect(address).toHaveValue('http://localhost:11434/v1');
  fireEvent.click(screen.getByText('LM Studio → http://localhost:1234/v1'));
  expect(address).toHaveValue('http://localhost:1234/v1');
  fireEvent.click(screen.getByText('🔍 Fetch Models'));
  expect(await screen.findByText('✓ Connected — 2 model(s) available')).toBeInTheDocument();
  expect(sent('fetch_custom_models')[0][1]).toEqual({ baseUrl: 'http://localhost:1234/v1', apiKey: '' });
  fireEvent.click(screen.getByText('💾 Save'));
  expect(await screen.findByText(/Saved — select "Custom \/ Ollama" from the model picker/)).toBeInTheDocument();
  expect(state.keys).toEqual({ CUSTOM_API_URL: 'http://localhost:1234/v1', CUSTOM_MODEL: 'llama3.1:8b' });
  expect(sent('remove_api_key')[0][1]).toEqual({ key: 'CUSTOM_API_KEY' });
  expect(onKeysChanged).toHaveBeenCalled();
});

test('a server that answers with no models, or does not answer, says so and saves nothing', async () => {
  state.models = [];
  await open();
  fireEvent.click(screen.getByText('Custom / Ollama'));
  await screen.findByPlaceholderText('http://localhost:11434/v1');
  fireEvent.click(screen.getByText('🔍 Fetch Models'));
  expect(await screen.findByText(/Connected but no models found\. Pull a model first/)).toBeInTheDocument();
  state.fetchError = 'connection refused';
  fireEvent.click(screen.getByText('🔍 Fetch Models'));
  expect(await screen.findByText('connection refused')).toBeInTheDocument();
  expect(screen.getByText('💾 Save').closest('button')).toBeDisabled();
  expect(sent('set_api_key')).toHaveLength(0);
});

test('Push to all devices sends the keys that are set in one call and says how many', async () => {
  state.keys = { ANTHROPIC_API_KEY: KEY, ANTHROPIC_MODEL: 'claude-sonnet-5-5', OPENAI_API_KEY: '   ', CUSTOM_API_URL: 'http://localhost:11434/v1', BRAVE_SEARCH_API_KEY: 'brave-made-up' };
  await open();
  fireEvent.click(screen.getByText('🔑 Push to all devices'));
  expect(await screen.findByText('✓ 3 keys queued for 2 device(s) — delivered on their next sync')).toBeInTheDocument();
  expect(sent('propagate_api_keys')).toHaveLength(1);
  // An address of a server on this machine is of no use to another device and stays here.
  expect(sent('propagate_api_keys')[0][1]).toEqual({ entries: [['ANTHROPIC_API_KEY', KEY], ['ANTHROPIC_MODEL', 'claude-sonnet-5-5'], ['BRAVE_SEARCH_API_KEY', 'brave-made-up']] });
});

test('Push to all devices with no key set, or with no device paired, says which', async () => {
  await open();
  fireEvent.click(screen.getByText('🔑 Push to all devices'));
  expect(await screen.findByText('No keys configured.')).toBeInTheDocument();
  expect(sent('propagate_api_keys')).toHaveLength(0);
  state.keys = { XAI_API_KEY: 'xai-made-up' };
  state.pushed = { peers: 0 };
  fireEvent.click(screen.getByText('🔑 Push to all devices'));
  expect(await screen.findByText('✓ Saved — no paired devices to deliver to yet')).toBeInTheDocument();
});

test('a key that arrives from another device shows up without reopening the page', async () => {
  await open();
  expect(within(group('Mistral')).getByText(/Not set/)).toBeInTheDocument();
  state.keys = { MISTRAL_API_KEY: 'made-up-mistral' };
  await waitFor(() => expect(mockHeard['api-keys-updated']).toBeDefined());
  await act(async () => { mockHeard['api-keys-updated'](); });
  expect(await within(group('Mistral')).findByText(/Configured/)).toBeInTheDocument();
});

test('on a phone, Ollama is reached through a paired or linked computer, in one tap', async () => {
  Object.defineProperty(window.navigator, 'userAgent', { value: 'Mozilla/5.0 (Linux; Android 16) Mobile', configurable: true });
  state.peers = [
    { device_id: 'd1', device_name: 'Den computer', host: '192.0.2.10', port: 57963, paired: true },
    { device_id: 'd2', device_name: 'Not paired', host: '192.0.2.11', port: 57963, paired: false },
  ];
  state.linked = [{ device_id: 'd3', device_name: 'Laptop', host: '192.0.2.12', port: 57963 }, { device_id: 'd1', device_name: 'Den computer', host: '192.0.2.10', port: 57963 }];
  state.keys = { CUSTOM_API_KEY: 'left-over' };
  const onKeysChanged = jest.fn();
  await open({ onKeysChanged });
  expect(sent('ollama_status')).toHaveLength(0);
  fireEvent.click(screen.getByText('Ollama (Local AI)'));
  const offers = await screen.findAllByText(/Connect to Ollama on/);
  expect(offers).toHaveLength(2);
  expect(screen.queryByText(/Not paired/)).not.toBeInTheDocument();
  expect(screen.queryByPlaceholderText('http://localhost:11434/v1')).not.toBeInTheDocument();
  fireEvent.click(offers[0]);
  expect(await screen.findByText('✓ Connected to Den computer — uses whichever Ollama model is selected on that desktop')).toBeInTheDocument();
  expect(state.keys).toEqual({ CUSTOM_API_URL: 'https://192.0.2.10:57963/api/ollama/v1', CUSTOM_MODEL: 'desktop' });
  expect(localStorage.getItem('zynkbot_preferred_model')).toBe('custom');
  expect(onKeysChanged).toHaveBeenCalled();
});

test('on a phone with no computer paired the Ollama part says what to do', async () => {
  Object.defineProperty(window.navigator, 'userAgent', { value: 'Mozilla/5.0 (Linux; Android 16) Mobile', configurable: true });
  await open();
  fireEvent.click(screen.getByText('Ollama (Local AI)'));
  expect(await screen.findByText(/No paired desktops found\. Open ZynkSync on your desktop and pair with this device to use Ollama\./)).toBeInTheDocument();
});

test('as a window of its own it draws nothing while closed, and its title and the cost guide when open', async () => {
  const { container, rerender } = render(<APIKeyModal isOpen={false} onClose={() => {}} />);
  expect(container).toBeEmptyDOMElement();
  expect(sent('get_api_keys')).toHaveLength(0);
  rerender(<APIKeyModal isOpen onClose={() => {}} />);
  expect(await screen.findByText('API Key Management')).toBeInTheDocument();
  expect(screen.queryByText('the cost guide')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('What will this cost?'));
  expect(screen.getByText('the cost guide')).toBeInTheDocument();
});

// The lists of cloud models kept up to date from the site (2026-12-31).
const SITE_LISTS = { checked: '2027-01-01', providers: { anthropic: { default: 'claude-sonnet-6', models: [
  { id: 'claude-sonnet-6', label: 'Claude Sonnet 6', price: [2, 2.5, 0.1, 10] },
  { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5', price: null },
] } } };

test("the site's list of models is shown, and its newest model is offered and never chosen for the person", async () => {
  state.keys = { ANTHROPIC_API_KEY: KEY };
  state.lists = SITE_LISTS;
  await open();
  fireEvent.click(screen.getByText('Anthropic (Claude)'));
  const box = group('Anthropic (Claude)');
  await waitFor(() => expect(within(box).getByText('Claude Sonnet 6')).toBeInTheDocument());
  const select = box.querySelector('select');
  expect([...select.querySelectorAll('option')].map(o => o.value)).toEqual(['claude-sonnet-6', 'claude-sonnet-5-5']);
  // The choice shown is the default of this build, which is what answers: nothing switched.
  expect(select.value).toBe('claude-sonnet-5-5');
  expect(sent('set_api_key')).toEqual([]);
  expect(within(box).getByText('The newest model from this company is Claude Sonnet 6.')).toBeInTheDocument();
  fireEvent.click(within(box).getByText('Switch to it'));
  await waitFor(() => expect(sent('set_api_key')).toEqual([['set_api_key', { key: 'ANTHROPIC_MODEL', value: 'claude-sonnet-6' }]]));
  await waitFor(() => expect(within(box).queryByText('Switch to it')).toBeNull());
  expect(box.querySelector('select').value).toBe('claude-sonnet-6');
  // A company the site sent no list for keeps the list built into this copy.
  fireEvent.click(screen.getByText('OpenAI (GPT)'));
  expect(group('OpenAI (GPT)').querySelectorAll('select option').length).toBeGreaterThan(5);
  expect(within(group('OpenAI (GPT)')).queryByText('Switch to it')).toBeNull();
});

test('the newest model is not offered where no key is saved, and one box can be shown open from the start', async () => {
  state.lists = SITE_LISTS;
  await open({ openGroup: 'ANTHROPIC_API_KEY' });
  const box = group('Anthropic (Claude)');
  await waitFor(() => expect(within(box).getByText('Claude Sonnet 6')).toBeInTheDocument());
  expect(within(box).queryByText('Switch to it')).toBeNull();
  expect(group('OpenAI (GPT)').querySelector('select')).toBeNull();
});

