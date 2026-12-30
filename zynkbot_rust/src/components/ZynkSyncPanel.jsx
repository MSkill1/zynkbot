import React, { useState, useEffect, useCallback } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { confirmDialog } from '../utils/confirmDialog';
import ControlsPage from './ControlsPage';

export default function ZynkSyncPanel({ userId, onOpenUserIdentity, onOpenChat, onIdentityAdopted, onMemoriesSynced }) {
  const [peers, setPeers] = useState([]);
  // Two entries with the same name — a reinstalled phone next to its old entry — are
  // told apart by age: the one heard from most recently keeps the name, the others are
  // shown as "name (old)". Display only; nothing is renamed (Matt, 2026-10-07, J37).
  const displayName = (peer) => {
    const key = (peer.device_name || '').trim().toLowerCase(); // "OnePlus" and "Oneplus" are the same phone to a person
    const same = peers.filter(p => (p.device_name || '').trim().toLowerCase() === key);
    if (same.length < 2) return peer.device_name;
    const newest = same.reduce((a, b) => (new Date(a.last_seen) >= new Date(b.last_seen) ? a : b));
    return peer.device_id === newest.device_id ? peer.device_name : `${peer.device_name} (old)`;
  };
  const [syncStatus, setSyncStatus] = useState('stopped');
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState('');
  const autoRefresh = true;
  const [pairingCode, setPairingCode] = useState('');
  const [localIp, setLocalIp] = useState('');
  const [pairingInput, setPairingInput] = useState('');
  const [pairingIPPart, setPairingIPPart] = useState('');
  const [pairingNumPart, setPairingNumPart] = useState('');
  const [showAddDevice, setShowAddDevice] = useState(false);
  // The two code cards behind "Add another device", once a device has joined (2026-12-29).
  const [showPairing, setShowPairing] = useState(false);

  // This device's name on the network. namePromptPurpose is null when the rename
  // control opened the prompt directly, or 'generate'/'add' when a pairing action
  // triggered it because no custom name has been set yet — resumed after saving.
  const [deviceName, setDeviceNameState] = useState('');
  const [hasCustomName, setHasCustomName] = useState(true); // true until checked, so nothing flashes
  const [showNamePrompt, setShowNamePrompt] = useState(false);
  const [namePromptPurpose, setNamePromptPurpose] = useState(null);
  const [nameDraft, setNameDraft] = useState('');

  const refreshDeviceName = useCallback(async () => {
    try {
      const [name, custom] = await Promise.all([
        invoke('get_device_name'),
        invoke('has_custom_device_name'),
      ]);
      setDeviceNameState(name);
      setHasCustomName(custom);
    } catch (error) {
      console.error('[ZynkSync] Failed to fetch device name:', error);
    }
  }, []);

  useEffect(() => { refreshDeviceName(); }, [refreshDeviceName]);

  const openNamePrompt = (purpose) => {
    setNameDraft(deviceName);
    setNamePromptPurpose(purpose);
    setShowNamePrompt(true);
  };

  const handleSaveDeviceName = async () => {
    const name = nameDraft.trim();
    if (!name) { setMessage('✗ Device name must not be empty'); return; }
    try {
      await invoke('set_device_name', { name });
      await refreshDeviceName();
      setShowNamePrompt(false);
      const purpose = namePromptPurpose;
      setNamePromptPurpose(null);
      // Resume whichever pairing action asked for a name in the first place.
      // nameConfirmed bypasses the hasCustomName check: the handler invoked here is
      // the closure from the render BEFORE the save, where hasCustomName was still
      // false, so it re-opened the prompt and the user had to name the device twice
      // (OnePlus fresh install, 2026-09-11). The flag is an object property so a
      // click event passed by an onClick binding can never satisfy it by accident.
      if (purpose === 'generate') handleGetPairingCode({ nameConfirmed: true });
      else if (purpose === 'add') handleAddDevice({ nameConfirmed: true });
    } catch (error) {
      setMessage(`✗ Failed to save device name: ${error}`);
    }
  };

  const fetchPeers = useCallback(async () => {
    try {
      const peers = await invoke('get_zynksync_peers');
      setPeers(peers || []);
    } catch (error) {
      console.error('[ZynkSync] Failed to fetch peers:', error);
    }
  }, []);

  // Pause auto-sync
  const handlePause = useCallback(async () => {
    if (loading) return;
    setLoading(true);
    try {
      setMessage('Pausing ZynkSync...');
      await invoke('stop_zynksync');
      setSyncStatus('stopped');
      setMessage('ZynkSync paused. Press Sync Now to sync immediately and resume.');
      setPairingCode('');
      setLocalIp('');
      setShowAddDevice(false);
    } catch (error) {
      setMessage('✗ Failed to pause: ' + error);
    } finally {
      setLoading(false);
    }
  }, [loading]);

  // Sync now: trigger immediate sync and resume auto-sync if paused
  const handleSyncNow = useCallback(async () => {
    if (loading) return;
    setLoading(true);
    try {
      setMessage('Syncing...');
      // Start/resume the service if it was paused
      if (syncStatus !== 'running') {
        await invoke('start_zynksync');
        setSyncStatus('running');
      }
      await fetchPeers();
      try {
        const results = await invoke('broadcast_sync_to_all_peers', { userId: userId || '' });
        const total = results.reduce((s, r) => s + (r.memories_sent || 0) + (r.memories_received || 0), 0);
        setMessage(total > 0 ? `✓ Synced — ${total} memories exchanged` : '✓ All devices already in sync');
        if (onMemoriesSynced) onMemoriesSynced();
      } catch {
        setMessage('✓ Resumed — no active peers to sync with yet');
      }
    } catch (error) {
      setMessage('✗ Sync failed: ' + error);
    } finally {
      setLoading(false);
      setTimeout(() => setMessage(''), 3000);
    }
  }, [loading, syncStatus, fetchPeers, userId, onMemoriesSynced]);

  // Refresh peer list (no sync). The fetch is faster than a frame, so without a
  // held-on state the button never visibly reacted and felt dead (Matt, 2026-10-07).
  const [refreshing, setRefreshing] = useState(false);
  const handleRefresh = useCallback(async () => {
    setRefreshing(true);
    setMessage('Refreshing...');
    await fetchPeers();
    setMessage('✓ Refreshed');
    setTimeout(() => setRefreshing(false), 600);
    setTimeout(() => setMessage(''), 2000);
  }, [fetchPeers]);

  // Leave the entire sync network
  const handleUnsync = useCallback(async () => {
    if (!await confirmDialog(
      'Leave the sync network?\n\n' +
      'This device will disconnect from all other devices. ' +
      'Your memories stay on this device — nothing is deleted. ' +
      'Other devices will also remove this device from their lists.\n\n' +
      'You can re-join the network at any time by entering a pairing code.'
    )) return;

    setLoading(true);
    setMessage('Leaving sync network...');
    try {
      const newUserId = await invoke('unsync_and_reset_identity');
      setPeers([]);
      setPairingCode('');
      setLocalIp('');
      setShowAddDevice(false);
      setMessage('✓ Left the sync network. Your memories are safe on this device.');
      if (onIdentityAdopted) onIdentityAdopted(newUserId);
    } catch (error) {
      setMessage('✗ Failed to unsync: ' + error);
    } finally {
      setLoading(false);
    }
  }, [onIdentityAdopted]);

  // Unread chat messages per synced device (same source the Link tab uses).
  const [unreadCounts, setUnreadCounts] = useState({});
  useEffect(() => {
    let cancelled = false;
    const poll = async () => {
      const counts = {};
      for (const p of peers) {
        try { counts[p.device_id] = await invoke('zchat_get_unread_count', { fromDeviceId: p.device_id }); }
        catch (_) { counts[p.device_id] = 0; }
      }
      if (!cancelled) setUnreadCounts(counts);
    };
    poll();
    const id = setInterval(poll, 5000);
    return () => { cancelled = true; clearInterval(id); };
  }, [peers]);

  const handleExpelDevice = useCallback(async (deviceId, deviceName) => {
    if (!await confirmDialog(
      `Remove "${deviceName}" from the network?\n\n` +
      'This device will be removed from all other devices in the network. ' +
      'If the device is online it will also be notified.\n\n' +
      'It can rejoin at any time by entering a new pairing code.'
    )) return;

    try {
      await invoke('expel_zynksync_device', { deviceId });
      setPeers(prev => prev.filter(p => p.device_id !== deviceId));
      setMessage(`✓ Removed ${deviceName} from the network.`);
    } catch (error) {
      setMessage(`✗ Failed to remove ${deviceName}: ` + error);
    }
  }, []);

  // Get pairing code and IP
  const handleGetPairingCode = async (opts) => {
    if (!hasCustomName && opts?.nameConfirmed !== true) { openNamePrompt('generate'); return; }
    try {
      const [code, ip] = await Promise.all([
        invoke('get_zynksync_pairing_code'),
        invoke('get_local_ip')
      ]);
      setPairingCode(code);
      setLocalIp(ip);
      setMessage('✓ Share the IP:code below with the other device');
    } catch (error) {
      setMessage(`✗ Failed to get pairing info: ${error}`);
    }
  };

  const handleCopyPairingInfo = () => {
    if (pairingCode && localIp) {
      navigator.clipboard.writeText(`${localIp}:${pairingCode}`);
      setMessage('✓ IP:Code copied to clipboard');
    }
  };

  // Add a device by entering a pairing code
  const handleAddDevice = async (opts) => {
    if (!hasCustomName && opts?.nameConfirmed !== true) { openNamePrompt('add'); return; }
    const input = pairingInput.trim();
    if (!input) {
      setMessage('✗ Please enter the pairing code in IP:code format');
      return;
    }
    const parts = input.split(':');
    if (parts.length !== 2) {
      setMessage('✗ Invalid format. Use IP:code (e.g., 192.168.0.100:456789)');
      return;
    }
    const [deviceIp, code] = parts;
    if (!deviceIp.trim() || !code.trim()) {
      setMessage('✗ Both IP and code are required');
      return;
    }
    if (code.trim().length !== 6 || !/^\d+$/.test(code.trim())) {
      setMessage('✗ Pairing code must be exactly 6 digits');
      return;
    }

    setLoading(true);
    setMessage('');
    try {
      const peer = await invoke('add_zynksync_device', {
        hostIp: deviceIp.trim(),
        pairingCode: code.trim()
      });

      if (peer.user_id && peer.user_id !== userId) {
        const confirmed = await confirmDialog(
          `⚠️ IDENTITY SYNC\n\n` +
          `Joining this network will:\n` +
          `• Migrate your memories to match the host's identity\n` +
          `• Start syncing with all devices on the network\n\n` +
          `Host: ${peer.device_name}\n\n` +
          `Continue?`
        );
        if (!confirmed) {
          setMessage('✗ Pairing canceled');
          setPairingInput('');
          setShowAddDevice(false);
          setLoading(false);
          return;
        }
        setMessage('⏳ Migrating memories to host identity...');
        try {
          const migratedCount = await invoke('migrate_user_memories', {
            oldUserId: userId,
            newUserId: peer.user_id
          });
          console.log('[ZynkSync] Migrated', migratedCount, 'memories');
          await invoke('set_user_identity', { userId: peer.user_id });
          if (onIdentityAdopted) onIdentityAdopted(peer.user_id);
          // Immediately sync with the host so any memories that arrived before
          // identity migration (or were cut off mid-transfer) are pulled in fresh
          // under the correct user_id, rather than waiting for the 60s auto-sync loop.
          setMessage(`⏳ Pulling memories from ${peer.device_name}...`);
          try {
            await invoke('broadcast_sync_to_all_peers', { userId: peer.user_id });
            if (onMemoriesSynced) onMemoriesSynced();
          } catch (syncErr) {
            console.warn('[ZynkSync] Post-pairing sync failed (will retry automatically):', syncErr);
          }
          setMessage(`✓ Joined network — memories synced with ${peer.device_name}`);
        } catch (identityError) {
          setMessage(`✗ Identity sync failed: ${identityError}`);
        }
      } else {
        setMessage(`✓ Joined network — syncing with ${peer.device_name}`);
      }

      setPairingInput('');
      setPairingIPPart('');
      setPairingNumPart('');
      setShowAddDevice(false);
      fetchPeers();
    } catch (error) {
      setMessage(`✗ Failed to join: ${error}`);
    } finally {
      setLoading(false);
    }
  };

  // Reflect the backend's current sync state. The backend already handles
  // auto-start on app launch based on the persisted sync_state.json — the
  // panel should NOT restart the service on mount, or the user's pause is
  // silently overridden every time the panel is reopened.
  useEffect(() => {
    let cancelled = false;
    const checkStatus = async () => {
      try {
        const isRunning = await invoke('get_zynksync_status');
        if (cancelled) return;
        setSyncStatus(isRunning ? 'running' : 'stopped');
        fetchPeers();
      } catch (error) {
        if (cancelled) return;
        console.error('[ZynkSync] Failed to check status:', error);
        setSyncStatus('stopped');
      }
    };
    checkStatus();
    // Re-check after 2s in case the panel opens before the backend has
    // finished its startup auto-start based on persisted state.
    const t = setTimeout(checkStatus, 2000);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Listen for pairing warnings
  useEffect(() => {
    let unlisten;
    const setup = async () => {
      unlisten = await listen('zynksync://warning', (event) => {
        const warning = event.payload;
        if (warning?.message) {
          setMessage(`${warning.severity === 'high' ? '⚠️' : 'ℹ️'} ${warning.message}`);
        }
      });
    };
    setup();
    return () => { if (typeof unlisten === 'function') unlisten(); };
  }, []);

  // Listen for remote unsync
  useEffect(() => {
    let unlisten;
    const setup = async () => {
      unlisten = await listen('zynksync-device-removed', () => {
        fetchPeers();
        setMessage('✓ A device left the network — peer list updated.');
      });
    };
    setup();
    return () => { if (typeof unlisten === 'function') unlisten(); };
  }, [fetchPeers]);

  // Listen for remote pause/resume
  useEffect(() => {
    let unlisten;
    const setup = async () => {
      unlisten = await listen('zynksync-status-changed', (event) => {
        const { status } = event.payload;
        if (status === 'paused') {
          setSyncStatus('stopped');
          setMessage('ZynkSync paused by another device. Press Sync Now to resume.');
        } else if (status === 'running') {
          setSyncStatus('running');
          setMessage('✓ ZynkSync resumed by another device.');
          fetchPeers();
        }
      });
    };
    setup();
    return () => { if (typeof unlisten === 'function') unlisten(); };
  }, [fetchPeers]);

  // Auto-refresh peer list every 30s when running
  useEffect(() => {
    if (syncStatus === 'running' && autoRefresh) {
      const interval = setInterval(fetchPeers, 30000);
      return () => clearInterval(interval);
    }
  }, [syncStatus, autoRefresh, fetchPeers]);

  const isRunning = syncStatus === 'running';
  const isAndroid = !!window.AndroidPaths;

  // The two cards that bring a device into the sync network: a code from this device, and
  // the box for a code from another. Both are drawn only while syncing runs.
  const pairingCards = (
    <>
      {/* Pairing: Generate Code */}
      {isRunning && (
        <div style={{
          marginBottom: '15px',
          padding: '12px',
          background: '#1e1f29',
          borderRadius: '6px',
          border: '1px solid #44475a'
        }}>
          <div style={{ color: '#ffb86c', fontWeight: 'bold', fontSize: '0.9rem', marginBottom: '8px' }}>
            <Icon name="key" /> Generate Code
          </div>
          <p style={{ fontSize: '0.82rem', color: '#9aa5c4', marginBottom: '6px', lineHeight: '1.5' }}>
            Any device can generate a code. The device that <em>enters</em> the code joins the existing network.
            Code expires in 10 minutes.
          </p>
          <p style={{ fontSize: '0.8rem', color: '#ff5555', marginBottom: '10px', lineHeight: '1.5' }}>
            ⚠️ <strong>Tip:</strong> The device with existing memories you care about should generate the code, not enter it.
          </p>
          {pairingCode && localIp ? (
            <div>
              <div style={{ marginBottom: '4px' }}>
                <div style={{ fontSize: '0.75rem', color: '#6272a4', marginBottom: '2px' }}>IP address</div>
                <div style={{
                  padding: '10px 14px',
                  background: '#282a36',
                  borderRadius: '4px',
                  fontFamily: 'monospace',
                  fontSize: '1.15rem',
                  color: '#50fa7b',
                  textAlign: 'center',
                  letterSpacing: '2px',
                  border: '2px solid #50fa7b',
                  whiteSpace: 'nowrap',
                  overflowX: 'auto'
                }}>
                  {localIp}
                </div>
              </div>
              <div style={{ marginBottom: '10px' }}>
                <div style={{ fontSize: '0.75rem', color: '#6272a4', marginBottom: '2px' }}>6-digit code</div>
                <div style={{
                  padding: '10px 14px',
                  background: '#282a36',
                  borderRadius: '4px',
                  fontFamily: 'monospace',
                  fontSize: '1.15rem',
                  color: '#50fa7b',
                  textAlign: 'center',
                  letterSpacing: '4px',
                  border: '2px solid #50fa7b'
                }}>
                  {pairingCode}
                </div>
              </div>
              <button
                onClick={handleCopyPairingInfo}
                style={{
                  width: '100%',
                  padding: '9px',
                  background: '#50fa7b',
                  color: '#282a36',
                  border: 'none',
                  borderRadius: '4px',
                  cursor: 'pointer',
                  fontSize: '0.85rem',
                  fontWeight: 'bold'
                }}
              >
                <Icon name="copy" /> Copy IP Address + Code
              </button>
              <button
                onClick={handleGetPairingCode}
                title="Replace this code with a fresh one"
                style={{
                  width: '100%',
                  marginTop: '8px',
                  padding: '9px',
                  background: 'rgba(80,250,123,0.15)',
                  color: '#50fa7b',
                  border: '1px solid #50fa7b',
                  borderRadius: '4px',
                  cursor: 'pointer',
                  fontWeight: 'bold',
                  fontSize: '0.88rem'
                }}
              >
                <Icon name="key" /> Generate New Code
              </button>
            </div>
          ) : (
            <button
              onClick={handleGetPairingCode}
              style={{
                width: '100%',
                padding: '9px',
                background: '#50fa7b',
                color: '#282a36',
                border: 'none',
                borderRadius: '4px',
                cursor: 'pointer',
                fontWeight: 'bold',
                fontSize: '0.88rem'
              }}
            >
              <Icon name="key" /> Generate Code
            </button>
          )}
        </div>
      )}

      {/* Enter Code from Another Device */}
      {isRunning && (
        <div style={{
          marginBottom: '15px',
          padding: '12px',
          background: '#1e1f29',
          borderRadius: '6px',
          border: '1px solid #44475a'
        }}>
          <div style={{ color: '#ffb86c', fontWeight: 'bold', marginBottom: '8px', fontSize: '0.9rem' }}>
            <Icon name="new" /> Enter Code from Another Device
          </div>
          {!showAddDevice ? (
            <button
              onClick={() => setShowAddDevice(true)}
              style={{
                width: '100%',
                padding: '8px',
                background: '#ffb86c',
                color: '#282a36',
                border: 'none',
                borderRadius: '4px',
                cursor: 'pointer',
                fontSize: '0.85rem',
                fontWeight: 'bold'
              }}
            >
              <Icon name="new" /> Enter IP:Code
            </button>
          ) : (
            <div>
              <div style={{ fontSize: '0.82rem', color: '#9aa5c4', marginBottom: '8px' }}>
                Enter the IP address and 6-digit code shown on the other device — they're displayed together as <span style={{ fontFamily: 'monospace', color: '#50fa7b' }}>192.168.x.x:123456</span>. Enter each part in its own box below.
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: '6px', marginBottom: '8px' }}>
                <div style={{ fontSize: '0.75rem', color: '#6272a4' }}>IP address (the numbers before the colon)</div>
                <input
                  type="text"
                  inputMode="decimal"
                  autoComplete="off"
                  autoCorrect="off"
                  autoCapitalize="off"
                  spellCheck="false"
                  placeholder="192.168.0.100"
                  value={pairingIPPart}
                  onChange={(e) => { setPairingIPPart(e.target.value); setPairingInput(e.target.value + ':' + pairingNumPart); }}
                  disabled={loading}
                  style={{
                    width: '100%', boxSizing: 'border-box',
                    padding: '11px', background: '#282a36',
                    border: '1px solid #44475a', borderRadius: '4px',
                    color: '#f8f8f2', fontSize: '1rem', fontFamily: 'monospace'
                  }}
                />
                <div style={{ fontSize: '0.75rem', color: '#6272a4' }}>6-digit code (the numbers after the colon)</div>
                <input
                  type="text"
                  inputMode="numeric"
                  autoComplete="off"
                  placeholder="123456"
                  value={pairingNumPart}
                  onChange={(e) => { setPairingNumPart(e.target.value); setPairingInput(pairingIPPart + ':' + e.target.value); }}
                  onKeyPress={(e) => { if (e.key === 'Enter' && !loading) handleAddDevice(); }}
                  disabled={loading}
                  style={{
                    width: '100%', boxSizing: 'border-box',
                    padding: '11px', background: '#282a36',
                    border: '1px solid #44475a', borderRadius: '4px',
                    color: '#f8f8f2', fontSize: '1rem', fontFamily: 'monospace'
                  }}
                />
                <div style={{ display: 'flex', gap: '8px' }}>
                  <button
                    onClick={handleAddDevice}
                    disabled={loading}
                    style={{
                      flex: 1, padding: '8px',
                      background: '#50fa7b', color: '#282a36',
                      border: 'none', borderRadius: '4px',
                      cursor: loading ? 'wait' : 'pointer',
                      fontSize: '0.85rem', fontWeight: 'bold',
                      opacity: loading ? 0.5 : 1
                    }}
                  >
                    <Icon name="new" /> Join Network
                  </button>
                  <button
                    onClick={() => { setShowAddDevice(false); setPairingInput(''); setPairingIPPart(''); setPairingNumPart(''); }}
                    disabled={loading}
                    style={{
                      flex: 1, padding: '8px',
                      background: '#44475a', color: '#f8f8f2',
                      border: 'none', borderRadius: '4px',
                      cursor: loading ? 'wait' : 'pointer',
                      fontSize: '0.85rem', fontWeight: 'bold',
                      opacity: loading ? 0.5 : 1
                    }}
                  >
                    Cancel
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      )}
    </>
  );

  // The devices in the network.
  const syncedDevices = (
    <>
      {/* Synced Devices List */}
      <div style={{ marginBottom: '15px' }}>
        {/* Listed flat (Matt, 2026-10-25): the page has the room, and a fold-out hid
            which devices were online. */}
        <div style={{ color: '#ffb86c', fontWeight: 'bold', marginBottom: '8px', fontSize: '0.9rem' }}>
          <Icon name="radio" /> Synced Devices ({peers.length})
        </div>

        {!isRunning ? (
          <div style={{
            background: '#1e1f29', padding: '14px', borderRadius: '6px',
            fontSize: '0.85rem', color: '#9aa5c4', lineHeight: '1.6'
          }}>
            Press <strong style={{ color: '#50fa7b' }}>Sync Now</strong> to resume syncing with your devices.
          </div>
        ) : peers.length === 0 ? (
          <div style={{
            background: '#1e1f29', padding: '14px', borderRadius: '6px',
            fontSize: '0.85rem', lineHeight: '1.6'
          }}>
            <div style={{ color: '#8be9fd', marginBottom: '8px' }}>No devices connected yet.</div>
            <div style={{ color: '#9aa5c4', marginBottom: '4px' }}>
              <strong>To join devices into a sync network:</strong>
            </div>
            <ol style={{ color: '#9aa5c4', marginLeft: '18px', marginTop: '4px', marginBottom: '10px' }}>
              <li>On the device with existing memories: Generate a code above</li>
              <li>On the other device: enter that IP:code here</li>
              <li>Repeat for each device you want in the network</li>
            </ol>
            <div style={{ color: '#6272a4', fontSize: '0.78rem', borderTop: '1px solid #44475a', paddingTop: '8px' }}>
              All devices on the same network share the same memory pool and sync automatically.
              Press <strong>Unsync</strong> above to leave the network at any time.
            </div>
          </div>
        ) : (
          <div style={{ maxHeight: '300px', overflowY: 'auto' }}>
            {peers.map((peer, idx) => (
              <div
                key={idx}
                style={{
                  background: '#1e1f29',
                  padding: '12px',
                  borderRadius: '4px',
                  marginBottom: '8px',
                  fontSize: '0.85rem',
                  border: `2px solid ${peer.is_online ? '#50fa7b' : '#44475a'}`
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                  <div style={{
                    width: '9px', height: '9px', borderRadius: '50%', flexShrink: 0,
                    background: peer.is_online ? '#50fa7b' : '#6272a4'
                  }} />
                  <div style={{ color: '#f8f8f2', fontWeight: 'bold', flex: 1 }}>
                    {displayName(peer)}
                  </div>
                  <div style={{ fontSize: '0.73rem', color: peer.is_online ? '#50fa7b' : '#6272a4', textAlign: 'right' }}>
                    {peer.is_online ? 'Online' : 'Offline'}
                    {(() => {
                      // "Last synced" (2026-10-28): when a round with this device last finished
                      // cleanly. Online but not synced for a while shows in amber, so a link that
                      // is up and not carrying anything is visible within minutes.
                      if (!peer.last_synced) return <div style={{ color: peer.is_online ? '#ffb86c' : '#6272a4' }}>Not synced since this app started</div>;
                      const secs = Math.max(0, Math.round((Date.now() - new Date(peer.last_synced).getTime()) / 1000));
                      const ago = secs < 10 ? 'just now' : secs < 90 ? `${secs} s ago` : secs < 5400 ? `${Math.round(secs / 60)} min ago` : `${Math.round(secs / 3600)} h ago`;
                      const stale = peer.is_online && secs > 300;
                      return <div style={{ color: stale ? '#ffb86c' : '#8be9fd' }}>Last synced {ago}</div>;
                    })()}
                  </div>
                  {/* A labelled button, not a faint ✕: Matt could not find the ✕ when
                      removing a stale entry during the sync pass (2026-10-07). */}
                  <button
                    onClick={() => handleExpelDevice(peer.device_id, peer.device_name)}
                    title={`Remove ${peer.device_name} from the network`}
                    style={{
                      background: 'transparent',
                      border: '1px solid #6272a4',
                      color: '#f8f8f2',
                      cursor: 'pointer',
                      fontSize: '0.75rem',
                      padding: '3px 8px',
                      borderRadius: '3px',
                      lineHeight: 1.2,
                      flexShrink: 0
                    }}
                    onMouseOver={e => { e.currentTarget.style.borderColor = '#ff5555'; e.currentTarget.style.color = '#ff5555'; }}
                    onMouseOut={e => { e.currentTarget.style.borderColor = '#6272a4'; e.currentTarget.style.color = '#f8f8f2'; }}
                  >Remove</button>
                </div>
                {/* Chat with your own device: a note to the phone, a link to the PC. Any
                    paired device can be messaged; no link pairing needed (2026-09-17). */}
                {onOpenChat && (
                  <div style={{ display: 'flex', gap: '8px', marginTop: '8px' }}>
                    <button
                      onClick={async () => {
                        try {
                          const identity = await invoke('get_user_identity');
                          onOpenChat(peer, identity.device_id);
                        } catch (e) { console.error('[ZynkSync] could not open chat:', e); }
                      }}
                      style={{
                        padding: '6px 14px',
                        background: '#bd93f9',
                        color: '#282a36',
                        border: 'none',
                        borderRadius: '4px',
                        cursor: 'pointer',
                        fontSize: '0.85rem',
                        fontWeight: 'bold',
                        flex: 1
                      }}
                    >
                      <Icon name="chat" /> Chat{unreadCounts[peer.device_id] > 0 && ` (${unreadCounts[peer.device_id]})`}
                    </button>
                  </div>
                )}
                <div style={{ color: '#6272a4', fontSize: '0.72rem', marginTop: '5px', paddingLeft: '17px' }}>
                  {peer.host}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </>
  );

  return (
    <div style={{ padding: '0 2px', marginBottom: '12px' }}>
      {/* No box of its own: the System Controls section already draws the card, and
          a second border inside it read as clutter and cost width on phones (2026-09-07). */}

      {/* This device's name, as shown to other devices on the network */}
      <div style={{ display: 'flex', alignItems: 'center', gap: '8px', marginBottom: '12px', fontSize: '0.85rem', color: '#9aa5c4' }}>
        <span>This device: <strong style={{ color: '#f8f8f2' }}>{deviceName || '…'}</strong></span>
        <button
          onClick={() => openNamePrompt(null)}
          title="Rename this device"
          style={{ background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', fontSize: '0.85rem', padding: '2px 4px' }}
        ><Icon name="edit" /> Rename</button>
      </div>

      {/* 4-Button Control Row */}
      <div style={{ display: 'flex', flexWrap: isAndroid ? 'wrap' : 'nowrap', gap: '8px', marginBottom: '15px' }}>

        {/* Pause / Sync Now */}
        <button
          onClick={isRunning ? handlePause : handleSyncNow}
          disabled={loading}
          style={{
            flex: isAndroid ? '1 1 calc(50% - 4px)' : 1,
            padding: '8px 10px',
            background: isRunning ? '#ffb86c' : '#50fa7b',
            color: '#282a36',
            border: 'none',
            borderRadius: '4px',
            cursor: loading ? 'wait' : 'pointer',
            fontSize: '0.82rem',
            fontWeight: 'bold',
            opacity: loading ? 0.5 : 1
          }}
          title={isRunning ? 'Pause auto-sync' : 'Sync now and resume auto-sync'}
        >
          {isRunning ? '⏸ Pause' : '▶ Sync Now'}
        </button>

        {/* Refresh */}
        <button
          onClick={handleRefresh}
          disabled={loading || refreshing}
          style={{
            flex: isAndroid ? '1 1 calc(50% - 4px)' : 1,
            padding: '8px 10px',
            background: refreshing ? '#8be9fd' : '#6272a4',
            color: refreshing ? '#282a36' : '#f8f8f2',
            border: 'none',
            borderRadius: '4px',
            cursor: loading ? 'wait' : 'pointer',
            fontSize: '0.82rem',
            fontWeight: 'bold',
            opacity: loading ? 0.5 : 1,
            transform: refreshing ? 'scale(0.97)' : 'none',
            transition: 'background 120ms, transform 120ms'
          }}
          title="Refresh peer list"
        >
          {refreshing ? '🔄 Refreshing…' : '🔄 Refresh'}
        </button>

        {/* Unsync */}
        <button
          onClick={handleUnsync}
          disabled={loading || peers.length === 0}
          style={{
            flex: isAndroid ? '1 1 calc(50% - 4px)' : 1,
            padding: '8px 10px',
            background: peers.length > 0 ? '#ff5555' : '#3a2a2a',
            color: peers.length > 0 ? '#f8f8f2' : '#6272a4',
            border: 'none',
            borderRadius: '4px',
            cursor: (loading || peers.length === 0) ? 'default' : 'pointer',
            fontSize: '0.82rem',
            fontWeight: 'bold',
            opacity: loading ? 0.5 : 1
          }}
          title="Leave the sync network"
        >
          ⏏ Unsync
        </button>

        {/* Identity */}
        <button
          onClick={onOpenUserIdentity}
          style={{
            flex: isAndroid ? '1 1 calc(50% - 4px)' : 1,
            padding: '8px 10px',
            background: '#bd93f9',
            color: '#282a36',
            border: 'none',
            borderRadius: '4px',
            cursor: 'pointer',
            fontSize: '0.82rem',
            fontWeight: 'bold'
          }}
          title="Manage your identity"
        >
          <Icon name="user" /> Identity
        </button>

      </div>

      {/* Status Badge */}
      <div style={{
        display: 'inline-block',
        padding: '5px 10px',
        background: isRunning ? '#1e3a1e' : '#2a2a1e',
        border: `1px solid ${isRunning ? '#50fa7b' : '#ffb86c'}`,
        borderRadius: '4px',
        fontSize: '0.78rem',
        fontWeight: 'bold',
        color: isRunning ? '#50fa7b' : '#ffb86c',
        marginBottom: '15px'
      }}>
        {isRunning ? '● Syncing automatically' : '○ Paused — press Sync Now to resume'}
      </div>

      {/* The order (Matt, 2026-12-29, of the ZynkLink page: "you're only going to ever need to
          use that once"; "if this is better, then do the same thing for Zinc Sync page").
          Before any device has joined, the two code cards come first. After that the devices
          lead, and the cards wait behind one closed line. */}
      {peers.length === 0 || !isRunning ? (
        <>
          {pairingCards}
          {syncedDevices}
        </>
      ) : (
        <>
          {syncedDevices}
          <button
            type="button"
            aria-expanded={showPairing}
            onClick={() => setShowPairing((v) => !v)}
            style={{ width: '100%', background: '#1e1f29', border: '1px solid #44475a', borderRadius: '6px', padding: '12px', marginBottom: showPairing ? '12px' : '15px', color: '#ffb86c', fontWeight: 'bold', fontSize: '0.9rem', cursor: 'pointer', display: 'flex', justifyContent: 'space-between', alignItems: 'center', textAlign: 'left' }}
          >
            <span><Icon name="key" /> Add another device</span>
            <span style={{ fontSize: '0.8rem' }}>{showPairing ? '▼' : '▶'}</span>
          </button>
          {showPairing && pairingCards}
        </>
      )}

      {/* Message */}
      {message && (
        <div style={{
          marginTop: '10px',
          padding: '10px',
          background: message.includes('✓') ? '#1e3a1e' : message.includes('⏳') ? '#1e1f29' : '#3a1e1e',
          border: `1px solid ${message.includes('✓') ? '#50fa7b' : message.includes('⏳') ? '#6272a4' : '#ff5555'}`,
          borderRadius: '4px',
          color: message.includes('✓') ? '#50fa7b' : message.includes('⏳') ? '#9aa5c4' : '#ff5555',
          fontSize: '0.85rem',
          whiteSpace: 'pre-line'
        }}>
          {message}
        </div>
      )}

      {showNamePrompt && (
        <ControlsPage icon="🔄" title="Name this device" accent="#8be9fd" size="small" zIndex={2200} closeLabel="Close"
          onClose={() => { setShowNamePrompt(false); setNamePromptPurpose(null); }}
        >
          {/* The shared page shell (ui-redo, 2026-11-18). */}
          <p style={{ margin: '0 0 8px', color: '#8be9fd', fontWeight: 'bold' }}>
            What should this device be called on the network?
          </p>
          <p style={{ margin: '0 0 12px', color: '#9aa5c4', fontSize: '0.82rem' }}>
            Other paired devices will show this name instead of a device ID. You can
            change it again any time from this panel.
          </p>
          <input
            type="text"
            autoFocus
            value={nameDraft}
            maxLength={40}
            placeholder="e.g. Matt's Pixel"
            onChange={(e) => setNameDraft(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter') handleSaveDeviceName(); }}
            className="search-input"
            style={{ width: '100%', boxSizing: 'border-box', marginBottom: '14px' }}
          />
          <div style={{ display: 'flex', gap: '8px', justifyContent: 'flex-end' }}>
            <button
              onClick={() => { setShowNamePrompt(false); setNamePromptPurpose(null); }}
              style={{ padding: '8px 16px', background: 'none', border: '1px solid #44475a', color: '#9aa5c4', borderRadius: '4px', cursor: 'pointer' }}
            >Cancel</button>
            <button
              onClick={handleSaveDeviceName}
              style={{ padding: '8px 16px', background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '4px', fontWeight: 'bold', cursor: 'pointer' }}
            >Save</button>
          </div>
        </ControlsPage>
      )}
    </div>
  );
}
