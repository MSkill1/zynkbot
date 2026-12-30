/* eslint-disable testing-library/no-node-access */
// The file-sharing panel (ZynkLink): linking two devices by a code, the folders a device
// shows the others, and the way into the chat. It had no screen test until 2026-12-21.
// The backend is stood in for; names and addresses are made up.
import React from 'react';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import ZynkLinkPanel from './ZynkLinkPanel';

const mockInvoke = jest.fn();
jest.mock('@tauri-apps/api/core', () => ({ invoke: (...a) => mockInvoke(...a) }));
const mockHeard = {};
jest.mock('@tauri-apps/api/event', () => ({ listen: async (name, fn) => { mockHeard[name] = fn; return () => { delete mockHeard[name]; }; } }));
jest.mock('./Icon', () => () => null);
jest.mock('./ZChatModal', () => ({ device, currentDeviceId, onClose }) => (
  <div>chat with {device.device_name} as {currentDeviceId} <button onClick={onClose}>close chat</button></div>
));
jest.mock('./ZynkFileBrowserModal', () => ({ shareName, shareId, deviceId, onClose }) => (
  <div>file list: {shareName} [{shareId} on {deviceId}] <button onClick={onClose}>close list</button></div>
));

let state;
const sent = (cmd) => mockInvoke.mock.calls.filter(c => c[0] === cmd);
const linked = (o) => ({ user_id: 'u-' + o.device_id, device_name: '', is_online: true, is_paused: false, needs_relink: false, linked_at: '2026-12-01T10:00:00Z', last_seen_at: null, ...o });
const folder = (o) => ({ device_id: 'this-device', share_name: '', local_path: '/home/sam/files', created_at: '2026-12-02T10:00:00Z', ...o });

beforeEach(() => {
  jest.clearAllMocks();
  Object.keys(mockHeard).forEach(k => delete mockHeard[k]);
  delete window.AndroidPaths;
  delete window.__zynkShareChanged;
  state = { mine: [], theirs: [], linked: [], unread: {}, code: { code: '482913' }, ip: '192.0.2.20', share: { success: true, share_id: 's-new' }, scan: { files_indexed: 7 } };
  mockInvoke.mockImplementation(async (cmd, args) => {
    const fail = state.fail && state.fail[cmd];
    if (fail) throw fail;
    switch (cmd) {
      case 'get_user_identity': return { device_id: 'this-device', user_id: 'u-sam' };
      case 'list_my_shared_directories': return { shared_directories: state.mine };
      case 'list_remote_directories': return { shared_directories: state.theirs };
      case 'list_zynklink_pairings': return { linked_users: state.linked };
      case 'zchat_get_unread_count': return state.unread[args.fromDeviceId] || 0;
      case 'get_local_ip': return state.ip;
      case 'generate_zynklink_code': return state.code;
      case 'link_with_zynklink_code': state.linked = [...state.linked, linked({ device_id: 'd-new', device_name: 'Workshop tablet' })]; return { message: 'Linked with Workshop tablet' };
      case 'revoke_zynklink_pairing': state.linked = state.linked.filter(u => u.device_id !== args.linkedDeviceId); return null;
      case 'toggle_zynklink_pause': state.linked = state.linked.map(u => u.device_id === args.linkedDeviceId ? { ...u, is_paused: args.paused } : u); return null;
      case 'share_directory': if (state.share.success) state.mine = [...state.mine, folder({ id: state.share.share_id, share_name: args.shareName, local_path: args.localPath })]; return state.share;
      case 'unshare_directory': state.mine = state.mine.filter(d => d.id !== args.shareId); return null;
      case 'scan_shared_directory': return state.scan;
      default: return null;
    }
  });
});

const open = async (props = {}) => {
  render(<ZynkLinkPanel apiBaseUrl="" userId="u-sam" {...props} />);
  await waitFor(() => expect(sent('zchat_get_unread_count').length + sent('list_zynklink_pairings').length).toBeGreaterThan(1));
  await screen.findByText(/Files from linked devices \(\d+\)/);
};

test('with nothing linked it explains itself and says both lists are empty', async () => {
  await open();
  expect(screen.getByText(/lets you browse and download files from another Zynkbot device/)).toBeInTheDocument();
  expect(screen.getByText('Files from linked devices (0)')).toBeInTheDocument();
  expect(screen.getByText('Nothing from a linked device yet. Link a device above and its files appear here.')).toBeInTheDocument();
  expect(screen.getByText('No folder of this device is shown to your linked devices yet. Name one above and tap Show.')).toBeInTheDocument();
  expect(screen.queryByText(/Linked Devices \(/)).not.toBeInTheDocument();
});

test('Generate Code shows this device\'s address and a code, and Copy puts the two together', async () => {
  const writeText = jest.fn();
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  await open();
  fireEvent.click(screen.getByText(/Generate Code \(For New Device\)/));
  expect(await screen.findByText('192.0.2.20')).toBeInTheDocument();
  expect(screen.getByText('482913')).toBeInTheDocument();
  expect(screen.getByText('✓ ZynkLink code generated! Share this with the other device.')).toBeInTheDocument();
  fireEvent.click(screen.getByText(/Copy IP Address \+ Code/));
  expect(writeText).toHaveBeenCalledWith('192.0.2.20:482913');
  expect(screen.getByText('✓ IP Address + Code copied to clipboard')).toBeInTheDocument();
});

test('when no code can be made it says why and shows none', async () => {
  state.fail = { generate_zynklink_code: 'the sync server is not running' };
  await open();
  fireEvent.click(screen.getByText(/Generate Code \(For New Device\)/));
  expect(await screen.findByText('✗ Failed to generate code: the sync server is not running')).toBeInTheDocument();
  expect(screen.queryByText(/Copy IP Address \+ Code/)).not.toBeInTheDocument();
});

test('a code from another device links the two, and the new device and its files are fetched at once', async () => {
  await open();
  fireEvent.click(screen.getByText(/Enter Code From Other User's Device/));
  expect(screen.getByText('Link').closest('button')).toBeDisabled();
  fireEvent.change(screen.getByPlaceholderText('192.168.0.100'), { target: { value: ' 192.0.2.30 ' } });
  fireEvent.change(screen.getByPlaceholderText('123456'), { target: { value: ' 771204 ' } });
  const before = sent('list_remote_directories').length;
  fireEvent.click(screen.getByText('Link'));
  expect(await screen.findByText('✓ Linked with Workshop tablet')).toBeInTheDocument();
  expect(sent('link_with_zynklink_code')[0][1]).toEqual({ code: '771204', deviceIp: '192.0.2.30' });
  expect(await screen.findByText(/Linked Devices \(1\)/)).toBeInTheDocument();
  expect(sent('list_remote_directories').length).toBeGreaterThan(before);
});

test('an address typed with a port is not sent, and a refused code says so', async () => {
  await open();
  fireEvent.click(screen.getByText(/Enter Code From Other User's Device/));
  fireEvent.change(screen.getByPlaceholderText('192.168.0.100'), { target: { value: '192.0.2.30:57963' } });
  fireEvent.change(screen.getByPlaceholderText('123456'), { target: { value: '771204' } });
  fireEvent.click(screen.getByText('Link'));
  expect(await screen.findByText('✗ Invalid format. Use IP:CODE (e.g., 192.168.0.100:456789)')).toBeInTheDocument();
  expect(sent('link_with_zynklink_code')).toHaveLength(0);

  state.fail = { link_with_zynklink_code: 'Invalid or expired code' };
  fireEvent.change(screen.getByPlaceholderText('192.168.0.100'), { target: { value: '192.0.2.30' } });
  fireEvent.click(screen.getByText('Link'));
  expect(await screen.findByText('✗ Failed to link: Invalid or expired code')).toBeInTheDocument();

  fireEvent.click(screen.getByText('Cancel'));
  expect(screen.queryByPlaceholderText('123456')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText(/Enter Code From Other User's Device/));
  expect(screen.getByPlaceholderText('192.168.0.100')).toHaveValue('');
});

test('the linked devices are folded away until asked for, then show their state', async () => {
  state.linked = [
    linked({ device_id: 'd-den', device_name: 'Den computer' }),
    linked({ device_id: 'd-0123456789abcdef', is_online: false, last_seen_at: '2026-12-20T08:00:00Z', needs_relink: true }),
    linked({ device_id: 'd-tab', device_name: 'Kitchen tablet', is_paused: true }),
  ];
  state.unread = { 'd-den': 3, 'd-tab': 5 };
  await open();
  expect(screen.queryByText(/lets you browse and download files/)).not.toBeInTheDocument();
  expect(screen.queryByText('Den computer')).not.toBeInTheDocument();
  fireEvent.click(screen.getByText(/Linked Devices \(3\)/));
  expect(screen.getByText('Den computer')).toBeInTheDocument();
  // A device that gave no name is shown by the start of its id.
  expect(screen.getByText('d-0123456789')).toBeInTheDocument();
  expect(screen.getAllByText(/● Online/)).toHaveLength(2);
  expect(screen.getByText(/● Offline/)).toBeInTheDocument();
  expect(screen.getByText(/Last seen:/)).toBeInTheDocument();
  expect(screen.getByText(/Link again: this device was linked by an older Zynkbot/)).toBeInTheDocument();
  expect(screen.getByText(/Link paused — chat and file sharing are suspended/)).toBeInTheDocument();
  const chats = await screen.findAllByText(/Chat/);
  await waitFor(() => expect(chats[0]).toHaveTextContent('Chat (3)'));
  // A paused link shows no count and its Chat cannot be opened.
  expect(chats[2]).toHaveTextContent(/^\s*Chat$/);
  expect(chats[2].closest('button')).toBeDisabled();
});

test('Chat opens the conversation with that device and clears its count', async () => {
  state.linked = [linked({ device_id: 'd-den', device_name: 'Den computer' })];
  state.unread = { 'd-den': 2 };
  await open();
  fireEvent.click(screen.getByText(/Linked Devices \(1\)/));
  const chat = await screen.findByText(/Chat \(2\)/);
  fireEvent.click(chat);
  expect(screen.getByText(/chat with Den computer as this-device/)).toBeInTheDocument();
  expect(screen.queryByText(/Chat \(2\)/)).not.toBeInTheDocument();
  state.unread = {};
  fireEvent.click(screen.getByText('close chat'));
  expect(screen.queryByText(/chat with Den computer/)).not.toBeInTheDocument();
});

test('Pause and Resume switch one link off and on again; Unlink removes it', async () => {
  state.linked = [linked({ device_id: 'd-den', device_name: 'Den computer' })];
  await open();
  fireEvent.click(screen.getByText(/Linked Devices \(1\)/));
  fireEvent.click(screen.getByText('⏸ Pause'));
  expect(await screen.findByText('✓ Link paused')).toBeInTheDocument();
  expect(sent('toggle_zynklink_pause')[0][1]).toEqual({ linkedDeviceId: 'd-den', paused: true });
  fireEvent.click(await screen.findByText('▶ Resume'));
  expect(await screen.findByText('✓ Link resumed')).toBeInTheDocument();
  expect(sent('toggle_zynklink_pause')[1][1]).toEqual({ linkedDeviceId: 'd-den', paused: false });
  await screen.findByText('⏸ Pause');
  fireEvent.click(screen.getByText(/Unlink/));
  expect(await screen.findByText('✓ Unlinked from device')).toBeInTheDocument();
  expect(sent('revoke_zynklink_pairing')[0][1]).toEqual({ linkedDeviceId: 'd-den' });
  await waitFor(() => expect(screen.queryByText(/Linked Devices \(/)).not.toBeInTheDocument());
});

test('on a computer a folder is shown to the linked devices read-only, and its files are listed at once', async () => {
  await open();
  const show = screen.getByText('Show').closest('button');
  expect(show).toBeDisabled();
  fireEvent.change(screen.getByPlaceholderText(/A name for the folder/), { target: { value: ' Manuals ' } });
  expect(show).toBeDisabled();
  fireEvent.change(screen.getByPlaceholderText(/C:\\MyFiles or \/home\/user\/files/), { target: { value: ' /home/sam/manuals ' } });
  fireEvent.click(show);
  expect(await screen.findByText('✓ Your linked devices can now see this folder')).toBeInTheDocument();
  expect(sent('share_directory')[0][1]).toEqual({ localPath: '/home/sam/manuals', shareName: 'Manuals', isReadable: true, isWritable: false });
  await waitFor(() => expect(sent('scan_shared_directory').some(c => c[1].shareId === 's-new' && c[1].maxFiles === 1000)).toBe(true));
  expect(await screen.findByText('Files from this device (1 folder)')).toBeInTheDocument();
  expect(screen.getByPlaceholderText(/A name for the folder/)).toHaveValue('');
});

test('a folder that cannot be shown says why and is not listed', async () => {
  state.share = { success: false, error: 'That folder does not exist' };
  await open();
  fireEvent.change(screen.getByPlaceholderText(/A name for the folder/), { target: { value: 'Manuals' } });
  fireEvent.change(screen.getByPlaceholderText(/C:\\MyFiles or \/home\/user\/files/), { target: { value: '/nowhere' } });
  fireEvent.click(screen.getByText('Show'));
  expect(await screen.findByText('✗ Could not show the folder to your linked devices: That folder does not exist')).toBeInTheDocument();
  expect(screen.getByText('Files from this device (0 folders)')).toBeInTheDocument();
});

test('each of this device\'s folders can be browsed, looked through again, and taken back', async () => {
  state.mine = [folder({ id: 's1', share_name: 'Recipes', local_path: '/home/sam/recipes' }), folder({ id: 's2', local_path: '/home/sam/plans' })];
  await open();
  // Every folder is looked through once when the panel opens.
  await waitFor(() => expect(sent('scan_shared_directory').map(c => c[1].shareId).sort()).toEqual(['s1', 's2']));
  expect(screen.getByText('Files from this device (2 folders)')).toBeInTheDocument();
  expect(screen.getByText('Recipes')).toBeInTheDocument();
  expect(screen.getByText('/home/sam/recipes')).toBeInTheDocument();
  fireEvent.click(screen.getAllByText(/Browse Files/)[0]);
  expect(screen.getByText(/file list: Files from this device: Recipes \[s1 on this-device\]/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('close list'));
  fireEvent.click(screen.getAllByText(/Rescan/)[0]);
  expect(await screen.findByText('✓ Done: 7 file(s) listed')).toBeInTheDocument();
  fireEvent.click(screen.getAllByText('Stop showing')[0]);
  expect(await screen.findByText('✓ Your linked devices no longer see this folder')).toBeInTheDocument();
  expect(sent('unshare_directory')[0][1]).toEqual({ shareId: 's1' });
  expect(await screen.findByText('Files from this device (1 folder)')).toBeInTheDocument();
});

test('a folder from a linked device is named for that device', async () => {
  state.linked = [linked({ device_id: 'd-den', device_name: 'Den computer' })];
  state.theirs = [
    folder({ id: 'r1', device_id: 'd-den', share_name: 'Manuals' }),
    folder({ id: 'r2', device_id: 'd-9f8e7d6c5b4a', share_name: 'ZynkbotShare' }),
  ];
  await open();
  expect(await screen.findByText('Files from linked devices (2)')).toBeInTheDocument();
  expect(await screen.findByText('Files from Den computer')).toBeInTheDocument();
  // A device whose name is not known is shown by the start of its id.
  expect(screen.getByText('Files from d-9f8e7d')).toBeInTheDocument();
  const browse = screen.getAllByText(/Browse Files/);
  fireEvent.click(browse[0]);
  expect(screen.getByText(/file list: Files from Den computer: Manuals \[r1 on d-den\]/)).toBeInTheDocument();
  fireEvent.click(screen.getByText('close list'));
  // A phone's own folder has no name of the person's choosing, so none is added.
  fireEvent.click(browse[1]);
  expect(screen.getByText(/file list: Files from d-9f8e7d \[r2 on d-9f8e7d6c5b4a\]/)).toBeInTheDocument();
});

test('a link made on the other device shows up here without waiting', async () => {
  await open();
  expect(screen.queryByText(/Linked Devices \(/)).not.toBeInTheDocument();
  state.linked = [linked({ device_id: 'd-den', device_name: 'Den computer' })];
  await waitFor(() => expect(mockHeard['zynklink-pairing-updated']).toBeDefined());
  await act(async () => { mockHeard['zynklink-pairing-updated']({ payload: {} }); });
  expect(await screen.findByText(/Linked Devices \(1\)/)).toBeInTheDocument();
});

test('Refresh says when it is done, and Identity opens the identity page', async () => {
  const onOpenUserIdentity = jest.fn();
  await open({ onOpenUserIdentity });
  const before = sent('list_remote_directories').length;
  fireEvent.click(screen.getByTitle('Refresh linked device list'));
  expect(await screen.findByText('✓ Refreshed')).toBeInTheDocument();
  expect(sent('list_remote_directories').length).toBeGreaterThan(before);
  fireEvent.click(screen.getByTitle('Manage your identity'));
  expect(onOpenUserIdentity).toHaveBeenCalled();
});

test('a phone has one folder of its own, no form for showing folders, and opens its file list by one button', async () => {
  window.AndroidPaths = { getShareDir: jest.fn(() => '/storage/emulated/0/Download/ZynkbotShare') };
  window.__zynkShareChanged = jest.fn(async () => {});
  state.mine = [folder({ id: 's-other', share_name: 'Old' }), folder({ id: 's-own', share_name: 'ZynkbotShare' })];
  await open();
  expect(window.AndroidPaths.getShareDir).toHaveBeenCalled();
  expect(window.__zynkShareChanged).toHaveBeenCalled();
  expect(screen.getByText('(files you download go here too)')).toBeInTheDocument();
  expect(screen.getByText(/This phone has a folder of its own named Zynkbot/)).toBeInTheDocument();
  expect(screen.queryByPlaceholderText(/A name for the folder/)).not.toBeInTheDocument();
  expect(screen.queryByText('Stop showing')).not.toBeInTheDocument();
  fireEvent.click(await screen.findByText(/Open Files from this device/));
  expect(screen.getByText(/file list: Files from this device \[s-own on this-device\]/)).toBeInTheDocument();
});

// 2026-12-29 (Matt: "We have generate code permanently open at the top, but you're only going
// to ever need to use that once"): once a device is linked the files lead, and the two code
// cards wait behind one closed line at the foot.
test('once a device is linked the files come first and the code cards wait behind "Link another device"', async () => {
  state.linked = [linked({ device_id: 'd-1', device_name: 'Kitchen tablet' })];
  await open();
  const text = () => document.body.textContent;
  const at = (t) => { const i = text().indexOf(t); expect(i).toBeGreaterThan(-1); return i; };
  // The order on the page: this device's files, the linked devices' files, the devices, the line.
  expect(at('Show a folder to your linked devices')).toBeLessThan(at('Files from linked devices (0)'));
  expect(at('Files from linked devices (0)')).toBeLessThan(at('Linked Devices (1)'));
  expect(at('Linked Devices (1)')).toBeLessThan(at('Link another device'));
  // With a device linked and no folder from it, the empty list no longer points "above".
  expect(screen.getByText('Nothing from a linked device yet. When a linked device shows a folder, its files appear here.')).toBeInTheDocument();
  // The cards are closed until the line is tapped.
  const line = screen.getByRole('button', { name: /Link another device/ });
  expect(line).toHaveAttribute('aria-expanded', 'false');
  expect(screen.queryByText(/Generate Code \(For New Device\)/)).toBeNull();
  expect(screen.queryByText(/Enter Code \(From Other User's Device\)/)).toBeNull();
  fireEvent.click(line);
  expect(line).toHaveAttribute('aria-expanded', 'true');
  expect(screen.getByText(/Enter Code \(From Other User's Device\)/)).toBeInTheDocument();
  // A code is made from there as before, and its message stands under the cards.
  fireEvent.click(screen.getByText(/Generate Code \(For New Device\)/));
  expect(await screen.findByText('482913')).toBeInTheDocument();
  expect(at('Link another device')).toBeLessThan(at('482913'));
  // Tapped again, the line closes the cards.
  fireEvent.click(line);
  expect(screen.queryByText('482913')).toBeNull();
});

test('before any device is linked the code cards are open at the top and there is no such line', async () => {
  await open();
  expect(screen.queryByRole('button', { name: /Link another device/ })).toBeNull();
  const text = document.body.textContent;
  expect(text.indexOf('Generate Code (For New Device)')).toBeGreaterThan(-1);
  expect(text.indexOf('Generate Code (For New Device)')).toBeLessThan(text.indexOf('Files from linked devices (0)'));
});

