// The sync panel had no screen test of its own until 2026-12-21, though pairing,
// leaving the network and removing a device all start here. The backend is stood in
// for; what is tested is what the panel shows and which command it sends.
import React from 'react';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import ZynkSyncPanel from './ZynkSyncPanel';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
const mockHeard = {};
jest.mock('@tauri-apps/api/event', () => ({ listen: async (name, fn) => { mockHeard[name] = fn; return () => { delete mockHeard[name]; }; } }));
const mockConfirm = jest.fn();
jest.mock('../utils/confirmDialog', () => ({ confirmDialog: (...a) => mockConfirm(...a) }));
jest.mock('./Icon', () => () => null);
jest.mock('./ControlsPage', () => ({ children, title, onClose, closeLabel }) => {
  const R = require('react');
  return R.createElement('div', { role: 'dialog', 'aria-label': title }, R.createElement('h1', null, title),
    R.createElement('button', { onClick: onClose }, closeLabel), children);
});

const peer = (o) => ({ device_id: 'd1', device_name: 'Kitchen tablet', host: '192.0.2.10', is_online: true, last_seen: '2026-12-21T10:00:00Z', last_synced: null, ...o });
let state;
const sent = (cmd) => mockInvoke.mock.calls.filter(c => c[0] === cmd);

beforeEach(() => {
  jest.clearAllMocks();
  Object.keys(mockHeard).forEach(k => delete mockHeard[k]);
  state = { running: true, peers: [], name: "Sam's desktop", custom: true, unread: {}, added: null, results: [] };
  mockConfirm.mockResolvedValue(true);
  mockInvoke.mockImplementation(async (cmd, args) => {
    switch (cmd) {
      case 'get_device_name': return state.name;
      case 'has_custom_device_name': return state.custom;
      case 'set_device_name': state.name = args.name; state.custom = true; return null;
      case 'get_zynksync_status': return state.running;
      case 'get_zynksync_peers': return state.peers;
      case 'zchat_get_unread_count': return state.unread[args.fromDeviceId] || 0;
      case 'start_zynksync': state.running = true; return null;
      case 'stop_zynksync': state.running = false; return null;
      case 'broadcast_sync_to_all_peers': return state.results;
      case 'get_zynksync_pairing_code': return '482913';
      case 'get_local_ip': return '192.0.2.7';
      case 'add_zynksync_device': if (state.addError) throw state.addError; return state.added;
      case 'migrate_user_memories': return 12;
      case 'set_user_identity': return null;
      case 'expel_zynksync_device': return null;
      case 'unsync_and_reset_identity': return 'new-owner';
      case 'get_user_identity': return { device_id: 'this-device' };
      default: return null;
    }
  });
});

const open = async (props = {}) => {
  const view = render(<ZynkSyncPanel userId="owner-a" {...props} />);
  await screen.findByText(/Syncing automatically|Paused — press Sync Now/);
  await waitFor(() => expect(sent('get_device_name').length).toBeGreaterThan(0));
  return view;
};
const typeCode = (ip, code) => {
  fireEvent.click(screen.getByText(/Enter IP:Code/));
  fireEvent.change(screen.getByPlaceholderText('192.168.0.100'), { target: { value: ip } });
  fireEvent.change(screen.getByPlaceholderText('123456'), { target: { value: code } });
  fireEvent.click(screen.getByText(/Join Network/));
};

test('running: the panel says so, names this device and lists each device with its state', async () => {
  state.peers = [
    peer({ device_id: 'd1', device_name: 'Kitchen tablet', is_online: true, last_synced: new Date(Date.now() - 4000).toISOString() }),
    peer({ device_id: 'd2', device_name: 'Phone', is_online: false, host: '192.0.2.11' }),
  ];
  await open();
  expect(screen.getByText('● Syncing automatically')).toBeInTheDocument();
  expect(await screen.findByText("Sam's desktop")).toBeInTheDocument();
  expect(await screen.findByText(/Synced Devices \(2\)/)).toBeInTheDocument();
  expect(screen.getByText('Kitchen tablet')).toBeInTheDocument();
  expect(screen.getByText('Online')).toBeInTheDocument();
  expect(screen.getByText('Offline')).toBeInTheDocument();
  expect(screen.getByText('Last synced just now')).toBeInTheDocument();
  expect(screen.getByText('Not synced since this app started')).toBeInTheDocument();
  // Opening the panel never starts the service by itself: a pause must survive it.
  expect(sent('start_zynksync')).toHaveLength(0);
});

test('two entries with one name: the one heard from last keeps it, the other reads "(old)"', async () => {
  state.peers = [
    peer({ device_id: 'd1', device_name: 'Phone', last_seen: '2026-12-01T08:00:00Z' }),
    peer({ device_id: 'd2', device_name: 'phone ', last_seen: '2026-12-21T08:00:00Z', host: '192.0.2.11' }),
  ];
  await open();
  expect(await screen.findByText('Phone (old)')).toBeInTheDocument();
  expect(screen.getByText('phone')).toBeInTheDocument();
});

test('how long ago a device synced is said in seconds, minutes and hours', async () => {
  const ago = (s) => new Date(Date.now() - s * 1000).toISOString();
  state.peers = [
    peer({ device_id: 'd1', device_name: 'One', last_synced: ago(40) }),
    peer({ device_id: 'd2', device_name: 'Two', last_synced: ago(600) }),
    peer({ device_id: 'd3', device_name: 'Three', last_synced: ago(7200) }),
  ];
  await open();
  expect(await screen.findByText(/Last synced 4\d s ago/)).toBeInTheDocument();
  expect(screen.getByText('Last synced 10 min ago')).toBeInTheDocument();
  expect(screen.getByText('Last synced 2 h ago')).toBeInTheDocument();
});

test('paused: no pairing part is offered, and Sync Now starts the service and syncs', async () => {
  state.running = false;
  state.results = [{ memories_sent: 3, memories_received: 4 }];
  const onMemoriesSynced = jest.fn();
  await open({ onMemoriesSynced });
  expect(screen.getByText('○ Paused — press Sync Now to resume')).toBeInTheDocument();
  expect(screen.queryByText(/Generate Code/)).not.toBeInTheDocument();
  expect(screen.queryByText(/Enter IP:Code/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByText('▶ Sync Now'));
  expect(await screen.findByText('✓ Synced — 7 memories exchanged')).toBeInTheDocument();
  expect(sent('start_zynksync')).toHaveLength(1);
  expect(sent('broadcast_sync_to_all_peers')[0][1]).toEqual({ userId: 'owner-a' });
  expect(onMemoriesSynced).toHaveBeenCalled();
  expect(screen.getByText('● Syncing automatically')).toBeInTheDocument();
});

test('Sync Now with nothing to exchange says the devices are in sync', async () => {
  state.running = false;
  state.results = [{ memories_sent: 0, memories_received: 0 }];
  await open();
  fireEvent.click(screen.getByText('▶ Sync Now'));
  expect(await screen.findByText('✓ All devices already in sync')).toBeInTheDocument();
});

test('Pause stops the service and takes a shown code away', async () => {
  await open();
  fireEvent.click(screen.getAllByText(/Generate Code/).pop());
  expect(await screen.findByText('482913')).toBeInTheDocument();
  fireEvent.click(screen.getByText('⏸ Pause'));
  expect(await screen.findByText('ZynkSync paused. Press Sync Now to sync immediately and resume.')).toBeInTheDocument();
  expect(sent('stop_zynksync')).toHaveLength(1);
  expect(screen.queryByText('482913')).not.toBeInTheDocument();
});

test('Generate Code shows the address and the six digits, and Copy puts both on the clipboard', async () => {
  const writeText = jest.fn();
  Object.assign(navigator, { clipboard: { writeText } });
  await open();
  fireEvent.click(screen.getAllByText(/Generate Code/).pop());
  expect(await screen.findByText('192.0.2.7')).toBeInTheDocument();
  expect(screen.getByText('482913')).toBeInTheDocument();
  fireEvent.click(screen.getByText(/Copy IP Address \+ Code/));
  expect(writeText).toHaveBeenCalledWith('192.0.2.7:482913');
  expect(screen.getByText('✓ IP:Code copied to clipboard')).toBeInTheDocument();
});

test('a device without a name of its own is named once, then the code follows by itself', async () => {
  state.custom = false;
  state.name = 'device-7f3a';
  await open();
  // The name and whether it is the device's own choice arrive together.
  await screen.findByText('device-7f3a');
  fireEvent.click(screen.getAllByText(/Generate Code/).pop());
  const page = await screen.findByRole('dialog', { name: 'Name this device' });
  expect(sent('get_zynksync_pairing_code')).toHaveLength(0);
  fireEvent.change(screen.getByPlaceholderText(/e\.g\./), { target: { value: "Sam's laptop" } });
  fireEvent.click(screen.getByText('Save'));
  // The fault of 2026-09-11: after Save the name was asked for a second time.
  expect(await screen.findByText('482913')).toBeInTheDocument();
  expect(sent('set_device_name')[0][1]).toEqual({ name: "Sam's laptop" });
  expect(sent('set_device_name')).toHaveLength(1);
  expect(page).not.toBeInTheDocument();
});

test('Rename: an empty name is refused, a name is saved', async () => {
  await open();
  await screen.findByText("Sam's desktop");
  fireEvent.click(screen.getByTitle('Rename this device'));
  const box = await screen.findByPlaceholderText(/e\.g\./);
  expect(box).toHaveValue("Sam's desktop");
  fireEvent.change(box, { target: { value: '   ' } });
  fireEvent.click(screen.getByText('Save'));
  expect(await screen.findByText('✗ Device name must not be empty')).toBeInTheDocument();
  expect(sent('set_device_name')).toHaveLength(0);
  fireEvent.change(box, { target: { value: 'Den computer' } });
  fireEvent.click(screen.getByText('Save'));
  await waitFor(() => expect(sent('set_device_name')[0][1]).toEqual({ name: 'Den computer' }));
  expect(await screen.findByText('Den computer')).toBeInTheDocument();
  // A plain rename starts no pairing.
  expect(sent('get_zynksync_pairing_code')).toHaveLength(0);
  expect(sent('add_zynksync_device')).toHaveLength(0);
});

test('a code that is not six digits, or an address left empty, is refused before anything is sent', async () => {
  await open();
  typeCode('192.0.2.20', '12345');
  expect(await screen.findByText('✗ Pairing code must be exactly 6 digits')).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('123456'), { target: { value: '12345a' } });
  fireEvent.click(screen.getByText(/Join Network/));
  expect(screen.getByText('✗ Pairing code must be exactly 6 digits')).toBeInTheDocument();
  fireEvent.change(screen.getByPlaceholderText('192.168.0.100'), { target: { value: '' } });
  fireEvent.change(screen.getByPlaceholderText('123456'), { target: { value: '123456' } });
  fireEvent.click(screen.getByText(/Join Network/));
  expect(await screen.findByText('✗ Both IP and code are required')).toBeInTheDocument();
  expect(sent('add_zynksync_device')).toHaveLength(0);
});

test('joining a device of the same owner asks nothing and moves no memories', async () => {
  state.added = { device_id: 'd9', device_name: 'Den computer', user_id: 'owner-a' };
  await open();
  typeCode(' 192.0.2.20 ', '654321');
  expect(await screen.findByText('✓ Joined network — syncing with Den computer')).toBeInTheDocument();
  expect(sent('add_zynksync_device')[0][1]).toEqual({ hostIp: '192.0.2.20', pairingCode: '654321' });
  expect(mockConfirm).not.toHaveBeenCalled();
  expect(sent('migrate_user_memories')).toHaveLength(0);
  expect(screen.queryByPlaceholderText('123456')).not.toBeInTheDocument();
});

test("joining another owner's network asks first, then moves the memories, takes the owner and syncs", async () => {
  state.added = { device_id: 'd9', device_name: 'Den computer', user_id: 'owner-b' };
  const onIdentityAdopted = jest.fn();
  const onMemoriesSynced = jest.fn();
  await open({ onIdentityAdopted, onMemoriesSynced });
  typeCode('192.0.2.20', '654321');
  expect(await screen.findByText('✓ Joined network — memories synced with Den computer')).toBeInTheDocument();
  expect(mockConfirm.mock.calls[0][0]).toMatch(/IDENTITY SYNC[\s\S]*Host: Den computer[\s\S]*Continue\?/);
  expect(sent('migrate_user_memories')[0][1]).toEqual({ oldUserId: 'owner-a', newUserId: 'owner-b' });
  expect(sent('set_user_identity')[0][1]).toEqual({ userId: 'owner-b' });
  expect(onIdentityAdopted).toHaveBeenCalledWith('owner-b');
  expect(sent('broadcast_sync_to_all_peers')[0][1]).toEqual({ userId: 'owner-b' });
  expect(onMemoriesSynced).toHaveBeenCalled();
  const order = mockInvoke.mock.calls.map(c => c[0]).filter(c => ['migrate_user_memories', 'set_user_identity', 'broadcast_sync_to_all_peers'].includes(c));
  expect(order).toEqual(['migrate_user_memories', 'set_user_identity', 'broadcast_sync_to_all_peers']);
});

test("saying no to another owner's network moves nothing and changes no owner", async () => {
  state.added = { device_id: 'd9', device_name: 'Den computer', user_id: 'owner-b' };
  mockConfirm.mockResolvedValue(false);
  const onIdentityAdopted = jest.fn();
  await open({ onIdentityAdopted });
  typeCode('192.0.2.20', '654321');
  expect(await screen.findByText('✗ Pairing canceled')).toBeInTheDocument();
  expect(sent('migrate_user_memories')).toHaveLength(0);
  expect(sent('set_user_identity')).toHaveLength(0);
  expect(onIdentityAdopted).not.toHaveBeenCalled();
});

test('a refused code shows what the other device answered', async () => {
  state.addError = 'the code has run out';
  await open();
  typeCode('192.0.2.20', '654321');
  expect(await screen.findByText('✗ Failed to join: the code has run out')).toBeInTheDocument();
  expect(screen.getByPlaceholderText('123456')).toBeInTheDocument();
});

test('Remove asks first; yes sends the removal and takes the row away, no sends nothing', async () => {
  state.peers = [peer({ device_id: 'd1', device_name: 'Kitchen tablet' }), peer({ device_id: 'd2', device_name: 'Phone', host: '192.0.2.11' })];
  await open();
  await screen.findByText('Kitchen tablet');
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(screen.getByTitle('Remove Kitchen tablet from the network'));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/Remove "Kitchen tablet" from the network\?/);
  expect(sent('expel_zynksync_device')).toHaveLength(0);
  expect(screen.getByText('Kitchen tablet')).toBeInTheDocument();
  fireEvent.click(screen.getByTitle('Remove Kitchen tablet from the network'));
  expect(await screen.findByText('✓ Removed Kitchen tablet from the network.')).toBeInTheDocument();
  expect(sent('expel_zynksync_device')[0][1]).toEqual({ deviceId: 'd1' });
  expect(screen.queryByText('Kitchen tablet')).not.toBeInTheDocument();
  expect(screen.getByText('Phone')).toBeInTheDocument();
});

test('Unsync is off with no devices; with devices it asks, leaves, and hands on the new owner', async () => {
  const onIdentityAdopted = jest.fn();
  const first = await open({ onIdentityAdopted });
  expect(screen.getByTitle('Leave the sync network')).toBeDisabled();
  first.unmount();
  state.peers = [peer({})];
  await open({ onIdentityAdopted });
  await screen.findByText('Kitchen tablet');
  mockConfirm.mockResolvedValueOnce(false);
  fireEvent.click(screen.getByTitle('Leave the sync network'));
  await waitFor(() => expect(mockConfirm).toHaveBeenCalledTimes(1));
  expect(mockConfirm.mock.calls[0][0]).toMatch(/Your memories stay on this device/);
  expect(sent('unsync_and_reset_identity')).toHaveLength(0);
  fireEvent.click(screen.getByTitle('Leave the sync network'));
  expect(await screen.findByText('✓ Left the sync network. Your memories are safe on this device.')).toBeInTheDocument();
  expect(onIdentityAdopted).toHaveBeenCalledWith('new-owner');
  expect(screen.queryByText('Kitchen tablet')).not.toBeInTheDocument();
  expect(screen.getByText(/Synced Devices \(0\)/)).toBeInTheDocument();
});

test('Chat shows unread messages and opens the chat with that device', async () => {
  state.peers = [peer({ device_id: 'd1', device_name: 'Kitchen tablet' })];
  state.unread = { d1: 3 };
  const onOpenChat = jest.fn();
  await open({ onOpenChat });
  const chat = await screen.findByText(/Chat \(3\)/);
  fireEvent.click(chat);
  await waitFor(() => expect(onOpenChat).toHaveBeenCalledWith(state.peers[0], 'this-device'));
});

test('without a way to open a chat no Chat button is drawn', async () => {
  state.peers = [peer({})];
  await open();
  await screen.findByText('Kitchen tablet');
  expect(screen.queryByText(/Chat/)).not.toBeInTheDocument();
});

test('what another device does is said here: a pause, a resume, a device that left, a warning', async () => {
  state.peers = [peer({})];
  await open();
  await waitFor(() => expect(Object.keys(mockHeard)).toEqual(expect.arrayContaining(['zynksync://warning', 'zynksync-device-removed', 'zynksync-status-changed'])));
  act(() => { mockHeard['zynksync-status-changed']({ payload: { status: 'paused' } }); });
  expect(await screen.findByText('ZynkSync paused by another device. Press Sync Now to resume.')).toBeInTheDocument();
  expect(screen.getByText('○ Paused — press Sync Now to resume')).toBeInTheDocument();
  act(() => { mockHeard['zynksync-status-changed']({ payload: { status: 'running' } }); });
  expect(await screen.findByText('✓ ZynkSync resumed by another device.')).toBeInTheDocument();
  const before = sent('get_zynksync_peers').length;
  act(() => { mockHeard['zynksync-device-removed']({}); });
  expect(await screen.findByText('✓ A device left the network — peer list updated.')).toBeInTheDocument();
  expect(sent('get_zynksync_peers').length).toBeGreaterThan(before);
  act(() => { mockHeard['zynksync://warning']({ payload: { severity: 'high', message: 'Two devices answer at one address' } }); });
  expect(await screen.findByText('⚠️ Two devices answer at one address')).toBeInTheDocument();
  act(() => { mockHeard['zynksync://warning']({ payload: { severity: 'low', message: 'A device was slow to answer' } }); });
  expect(await screen.findByText('ℹ️ A device was slow to answer')).toBeInTheDocument();
});

test('with no devices the panel says how to join them', async () => {
  await open();
  expect(await screen.findByText('No devices connected yet.')).toBeInTheDocument();
  expect(screen.getByText(/On the device with existing memories: Generate a code above/)).toBeInTheDocument();
});

// 2026-12-29 (Matt, of the ZynkLink page: "you're only going to ever need to use that once";
// "do the same thing for Zinc Sync page"): once a device has joined, the devices lead and the
// two code cards wait behind one closed line.
test('once a device has joined, the devices come first and the code cards wait behind "Add another device"', async () => {
  state.peers = [peer({})];
  await open();
  await screen.findByText('Kitchen tablet');
  const text = () => document.body.textContent;
  expect(text().indexOf('Synced Devices (1)')).toBeLessThan(text().indexOf('Add another device'));
  const line = screen.getByRole('button', { name: /Add another device/ });
  expect(line).toHaveAttribute('aria-expanded', 'false');
  expect(screen.queryByText('Enter Code from Another Device')).toBeNull();
  expect(screen.queryByRole('button', { name: /Generate Code/ })).toBeNull();
  fireEvent.click(line);
  expect(line).toHaveAttribute('aria-expanded', 'true');
  expect(screen.getByText('Enter Code from Another Device')).toBeInTheDocument();
  // A code is made from there as before.
  fireEvent.click(screen.getByRole('button', { name: /Generate Code/ }));
  expect(await screen.findByText('482913')).toBeInTheDocument();
  fireEvent.click(line);
  expect(screen.queryByText('Enter Code from Another Device')).toBeNull();
});

test('with no device yet, or while paused, there is no such line', async () => {
  await open();
  expect(screen.queryByRole('button', { name: /Add another device/ })).toBeNull();
  expect(screen.getByText('Enter Code from Another Device')).toBeInTheDocument();
  expect(document.body.textContent.indexOf('Enter Code from Another Device')).toBeLessThan(document.body.textContent.indexOf('Synced Devices (0)'));
});

test('paused with devices: no line and no code cards, as before', async () => {
  state.peers = [peer({})]; state.running = false;
  await open();
  expect(screen.queryByRole('button', { name: /Add another device/ })).toBeNull();
  expect(screen.queryByText('Enter Code from Another Device')).toBeNull();
});

