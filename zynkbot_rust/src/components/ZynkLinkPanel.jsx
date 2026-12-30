import React, { useState, useEffect, useCallback } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import ZChatModal from './ZChatModal';
import ZynkFileBrowserModal from './ZynkFileBrowserModal';
import { OWN_FILES, OWN_FILES_NOTE, filesFrom, fileListTitle } from '../utils/shareNames';

export default function ZynkLinkPanel({ apiBaseUrl, onOpenUserIdentity, userId }) {
  const [sharedDirs, setSharedDirs] = useState([]);
  const [remoteDirs, setRemoteDirs] = useState([]);
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState('');
  // Refresh status is shown on the button itself. It used to go through `message`, which is
  // drawn at the bottom of the panel, far from the button, and cleared after 2 s.
  const [refreshState, setRefreshState] = useState('idle'); // 'idle' | 'busy' | 'done'
  const [newDirPath, setNewDirPath] = useState('');
  const [newShareName, setNewShareName] = useState('');
  const [browserShare, setBrowserShare] = useState(null);
  const [showLinkedDevices, setShowLinkedDevices] = useState(false);
  // The two code cards behind "Link another device", once a device is linked (2026-12-29).
  const [showPairing, setShowPairing] = useState(false);
  const [codeToAccept, setCodeToAccept] = useState('');
  const [codeIPPart, setCodeIPPart] = useState('');
  const [codeNumPart, setCodeNumPart] = useState('');
  const [linkedUsers, setLinkedUsers] = useState([]);
  const [generatedIP, setGeneratedIP] = useState(null);
  const [generatedNumCode, setGeneratedNumCode] = useState(null);
  const [chatDevice, setChatDevice] = useState(null); // Track which device chat is open for
  const [localDeviceId, setLocalDeviceId] = useState('');
  const [unreadCounts, setUnreadCounts] = useState({}); // Map of device_id -> unread count
  const [showEnterCodeInput, setShowEnterCodeInput] = useState(false); // Toggle for enter code input
  const isAndroid = !!window.AndroidPaths;

  const fetchSharedDirectories = useCallback(async () => {
    try {
      const data = await invoke('list_my_shared_directories');
      setSharedDirs(data.shared_directories || []);
    } catch (error) {
      console.debug('[ZynkLink] Failed to fetch shared directories:', error);
    }
  }, []);

  const fetchRemoteDirectories = useCallback(async () => {
    try {
      const data = await invoke('list_remote_directories');
      setRemoteDirs(data.shared_directories || []);
    } catch (error) {
      console.error('[ZynkLink] Failed to fetch remote directories:', error);
    }
  }, []);

  const fetchLinkedUsers = useCallback(async () => {
    try {
      const data = await invoke('list_zynklink_pairings');
      setLinkedUsers(data.linked_users || []);
    } catch (error) {
      console.debug('[ZynkLink] Failed to fetch linked users:', error);
    }
  }, []);

  const handleRefresh = useCallback(async () => {
    setRefreshState('busy');
    await Promise.all([fetchSharedDirectories(), fetchRemoteDirectories(), fetchLinkedUsers()]);
    setRefreshState('done');
    setTimeout(() => setRefreshState('idle'), 2000);
  }, [fetchSharedDirectories, fetchRemoteDirectories, fetchLinkedUsers]);

  const fetchUnreadCounts = useCallback(async () => {
    try {
      const data = await invoke('list_zynklink_pairings');
      const users = data.linked_users || [];

      const counts = {};
      for (const user of users) {
        try {
          const count = await invoke('zchat_get_unread_count', {
            fromDeviceId: user.device_id
          });
          counts[user.device_id] = count;
        } catch (error) {
          console.debug(`[ZChat] Failed to get unread count for ${user.device_id}:`, error);
          counts[user.device_id] = 0;
        }
      }
      setUnreadCounts(counts);
    } catch (error) {
      console.debug('[ZChat] Failed to fetch unread counts:', error);
    }
  }, []);

  useEffect(() => {
    // Get local device ID for chat
    const getDeviceId = async () => {
      try {
        const identity = await invoke('get_user_identity');
        setLocalDeviceId(identity.device_id);
      } catch (error) {
        console.error('[ZynkLink] Failed to get device ID:', error);
      }
    };

    // Auto-scan all local shared directories on panel open
    const autoScanSharedDirectories = async () => {
      try {
        const data = await invoke('list_my_shared_directories');
        const dirs = data.shared_directories || [];

        if (dirs.length > 0) {
          console.log(`[ZynkLink] Auto-scanning ${dirs.length} shared directories...`);

          // Scan all directories in parallel (lightweight operation)
          const scanPromises = dirs.map(dir =>
            invoke('scan_shared_directory', { shareId: dir.id, maxFiles: 1000 })
              .catch(err => console.debug(`[ZynkLink] Auto-scan failed for ${dir.id}:`, err))
          );

          await Promise.all(scanPromises);
          console.log('[ZynkLink] Auto-scan complete');
        }
      } catch (error) {
        console.debug('[ZynkLink] Auto-scan error:', error);
      }
    };

    if (window.AndroidPaths) {
      // The folder path used to be kept in state for display; the redesigned panel no longer
      // shows it. The call is kept exactly as it was.
      window.AndroidPaths.getShareDir();
      // App.jsx keeps the share record right (one share, at this folder) and re-indexes
      // it; files can arrive through the Files app or the Share button at any time, so
      // do that again whenever the panel opens.
      Promise.resolve(window.__zynkShareChanged?.()).then(() => fetchSharedDirectories()).catch(() => {});
    }

    getDeviceId();
    fetchSharedDirectories();
    fetchRemoteDirectories();
    fetchLinkedUsers();
    fetchUnreadCounts();
    autoScanSharedDirectories(); // Auto-scan on mount

    const interval = setInterval(() => {
      fetchSharedDirectories();
      fetchRemoteDirectories();
      fetchLinkedUsers();
      fetchUnreadCounts();
    }, 5000);  // Refresh every 5 seconds for faster updates
    return () => clearInterval(interval);
  }, [fetchSharedDirectories, fetchRemoteDirectories, fetchLinkedUsers, fetchUnreadCounts]);

  // Listen for immediate pairing updates from backend
  useEffect(() => {
    let unlisten;

    const setupListener = async () => {
      try {
        unlisten = await listen('zynklink-pairing-updated', (event) => {
          console.log('[ZynkLink] Pairing updated event received:', event.payload);
          // Immediately refresh all lists to show the newly linked device
          fetchSharedDirectories();
          fetchRemoteDirectories();
          fetchLinkedUsers();
        });
      } catch (error) {
        console.error('[ZynkLink] Failed to setup event listener:', error);
      }
    };

    setupListener();

    return () => {
      if (typeof unlisten === 'function') {
        unlisten();
      }
    };
  }, [fetchSharedDirectories, fetchRemoteDirectories, fetchLinkedUsers]);

  const handleGenerateCode = async () => {
    console.log('[ZynkLink] Generating code...');
    setLoading(true);
    setMessage('');
    try {
      // Get local IP and generate code
      const localIp = await invoke('get_local_ip');
      const result = await invoke('generate_zynklink_code');
      console.log('[ZynkLink] Code generated:', result.code, 'Local IP:', localIp);

      setGeneratedIP(localIp);
      setGeneratedNumCode(result.code);
      setMessage(`✓ ZynkLink code generated! Share this with the other device.`);
    } catch (error) {
      console.error('[ZynkLink] Failed to generate code:', error);
      setMessage('✗ Failed to generate code: ' + error);
    } finally {
      setLoading(false);
    }
  };

  const handleAcceptCode = async () => {
    if (!codeToAccept.trim()) return;

    // Parse IP:CODE format (e.g., "192.168.0.100:456789")
    const input = codeToAccept.trim();
    const parts = input.split(':');

    if (parts.length !== 2) {
      setMessage('✗ Invalid format. Use IP:CODE (e.g., 192.168.0.100:456789)');
      return;
    }

    const [deviceIp, code] = parts;

    setLoading(true);
    setMessage('');
    try {
      console.log('[ZynkLink] Linking with device:', deviceIp, 'code:', code);
      const result = await invoke('link_with_zynklink_code', {
        code: code.trim(),
        deviceIp: deviceIp.trim()
      });
      setMessage(`✓ ${result.message}`);
      setCodeToAccept('');
      fetchLinkedUsers();
      fetchRemoteDirectories();
    } catch (error) {
      console.error('[ZynkLink] Failed to link:', error);
      setMessage('✗ Failed to link: ' + error);
    } finally {
      setLoading(false);
    }
  };

  const handleUnlinkUser = async (linkedDeviceId) => {
    setLoading(true);
    setMessage('');
    try {
      await invoke('revoke_zynklink_pairing', { linkedDeviceId });
      setMessage(`✓ Unlinked from device`);
      fetchLinkedUsers();
      fetchRemoteDirectories();
    } catch (error) {
      setMessage('✗ Failed to unlink: ' + error);
    } finally {
      setLoading(false);
    }
  };

  const handleTogglePause = async (linkedDeviceId, currentlyPaused) => {
    setLoading(true);
    setMessage('');
    try {
      await invoke('toggle_zynklink_pause', { linkedDeviceId, paused: !currentlyPaused });
      setMessage(currentlyPaused ? '✓ Link resumed' : '✓ Link paused');
      fetchLinkedUsers();
    } catch (error) {
      setMessage('✗ Failed to toggle pause: ' + error);
    } finally {
      setLoading(false);
    }
  };

  const handleShareDirectory = async (overridePath) => {
    const localPath = (overridePath || newDirPath).trim();
    const shareName = newShareName.trim() || (overridePath ? 'ZynkbotShare' : '');
    if (!localPath || !shareName) return;

    setLoading(true);
    setMessage('');
    try {
      const data = await invoke('share_directory', {
        localPath,
        shareName,
        isReadable: true,
        isWritable: false
      });

      if (data.success && data.share_id) {
        setMessage(`✓ Your linked devices can now see this folder`);
        setNewDirPath('');
        setNewShareName('');
        fetchSharedDirectories();

        // Automatically scan the new share
        await invoke('scan_shared_directory', { shareId: data.share_id, maxFiles: 1000 });
      } else {
        setMessage('✗ Could not show the folder to your linked devices: ' + (data.error || 'Unknown error'));
      }
    } catch (error) {
      setMessage('✗ Error: ' + error);
    } finally {
      setLoading(false);
    }
  };

  const handleUnshareDirectory = async (shareId) => {
    setLoading(true);
    setMessage('');
    try {
      await invoke('unshare_directory', { shareId });
      setMessage(`✓ Your linked devices no longer see this folder`);
      fetchSharedDirectories();
    } catch (error) {
      setMessage('✗ Error: ' + error);
    } finally {
      setLoading(false);
    }
  };

  const handleRescanDirectory = async (shareId, shareName) => {
    setLoading(true);
    setMessage(`Looking for new files in ${shareName || 'the folder'}...`);
    try {
      const result = await invoke('scan_shared_directory', { shareId, maxFiles: 1000 });
      const filesIndexed = result?.files_indexed || 0;
      setMessage(`✓ Done: ${filesIndexed} file(s) listed`);
      setTimeout(() => setMessage(''), 3000);
    } catch (error) {
      console.error('[ZynkLink] Rescan error:', error);
      setMessage(`✗ Could not look for new files: ${error}`);
      setTimeout(() => setMessage(''), 5000);
    } finally {
      setLoading(false);
    }
  };

  const handleOpenChat = (user) => {
    // Open chat modal
    setChatDevice(user);
    // Clear unread count for this device
    setUnreadCounts(prev => ({ ...prev, [user.device_id]: 0 }));
    // Note: Messages will be marked as read in ZChatModal when it fetches them
  };


  // The two cards that link a device: this device's code, and the box for a code from another.
  const pairingCards = (
    <>
      {/* This Device's Link Info (matches ZynkSync layout) */}
      <div style={{
        background: '#1e1f29',
        padding: '15px',
        borderRadius: '6px',
        marginBottom: '20px',
        border: '1px solid #44475a'
      }}>
        <div style={{ color: '#ffb86c', fontWeight: 'bold', fontSize: '0.95rem', marginBottom: '10px' }}>
          <Icon name="key" /> Generate Code (Current Device)
        </div>
        <p style={{ fontSize: '0.85rem', color: '#9aa5c4', marginBottom: '10px', lineHeight: '1.5' }}>
          Generate a pairing code to link this device with another for file sharing and chat (code expires in 5 minutes):
        </p>
        <button
          onClick={handleGenerateCode}
          disabled={loading}
          style={{
            padding: '8px 16px',
            background: '#50fa7b',
            color: '#282a36',
            border: 'none',
            borderRadius: '4px',
            cursor: loading ? 'wait' : 'pointer',
            fontWeight: 'bold',
            fontSize: '0.9rem',
            marginBottom: '10px',
            width: '100%'
          }}
        >
          <Icon name="link" /> Generate Code (For New Device)
        </button>
        {generatedIP && generatedNumCode && (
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
                {generatedIP}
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
                {generatedNumCode}
              </div>
            </div>
            <button
              onClick={() => { navigator.clipboard.writeText(`${generatedIP}:${generatedNumCode}`); setMessage('✓ IP Address + Code copied to clipboard'); }}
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
          </div>
        )}
      </div>

      {/* Link to Device (matches ZynkSync "Add Device") */}
      <div style={{
        background: '#1e1f29',
        padding: '15px',
        borderRadius: '6px',
        marginBottom: '20px',
        border: '1px solid #44475a'
      }}>
        <div style={{ color: '#ffb86c', fontWeight: 'bold', fontSize: '0.95rem', marginBottom: '10px' }}>
          <Icon name="new" /> Enter Code (From Other User's Device)
        </div>
        <p style={{ fontSize: '0.85rem', color: '#9aa5c4', marginBottom: '10px', lineHeight: '1.5' }}>
          Enter the IP:code from another user's device to link for file sharing and chat:
        </p>
        {!showEnterCodeInput ? (
          <button
            onClick={() => setShowEnterCodeInput(true)}
            style={{
              padding: '8px 16px',
              background: '#ffb86c',
              color: '#282a36',
              border: 'none',
              borderRadius: '4px',
              cursor: 'pointer',
              fontSize: '0.85rem',
              fontWeight: 'bold',
              width: '100%'
            }}
          >
            <Icon name="new" /> Enter Code From Other User's Device
          </button>
        ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: '8px', marginTop: '10px' }}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '6px' }}>
            <div>
              <div style={{ fontSize: '0.75rem', color: '#6272a4', marginBottom: '2px' }}>IP address (the numbers before the colon)</div>
              <input
                type="text"
                inputMode="decimal"
                value={codeIPPart}
                onChange={(e) => { setCodeIPPart(e.target.value); setCodeToAccept(e.target.value + ':' + codeNumPart); }}
                placeholder="192.168.0.100"
                style={{
                  width: '100%', boxSizing: 'border-box',
                  padding: '10px', background: '#282a36',
                  border: '1px solid #44475a', borderRadius: '4px',
                  color: '#f8f8f2', fontSize: '0.9rem', fontFamily: 'monospace'
                }}
              />
            </div>
            <div>
              <div style={{ fontSize: '0.75rem', color: '#6272a4', marginBottom: '2px' }}>6-digit code (the numbers after the colon)</div>
              <input
                type="text"
                inputMode="numeric"
                value={codeNumPart}
                onChange={(e) => { setCodeNumPart(e.target.value); setCodeToAccept(codeIPPart + ':' + e.target.value); }}
                placeholder="123456"
                style={{
                  width: '100%', boxSizing: 'border-box',
                  padding: '10px', background: '#282a36',
                  border: '1px solid #44475a', borderRadius: '4px',
                  color: '#f8f8f2', fontSize: '0.9rem', fontFamily: 'monospace'
                }}
              />
            </div>
          </div>
          <div style={{ display: 'flex', gap: '8px' }}>
            <button
              onClick={handleAcceptCode}
              disabled={!codeToAccept.trim() || loading}
              style={{
                flex: 1,
                padding: '10px 20px',
                background: !codeToAccept.trim() || loading ? '#44475a' : '#50fa7b',
                color: '#282a36',
                border: 'none',
                borderRadius: '4px',
                cursor: (codeToAccept.trim() && !loading) ? 'pointer' : 'not-allowed',
                fontWeight: 'bold',
                fontSize: '0.9rem'
              }}
            >
              Link
            </button>
            <button
              onClick={() => {
                setShowEnterCodeInput(false);
                setCodeToAccept('');
                setCodeIPPart('');
                setCodeNumPart('');
              }}
              disabled={loading}
              style={{
                flex: 1,
                padding: '10px 20px',
                background: '#44475a',
                color: '#f8f8f2',
                border: 'none',
                borderRadius: '4px',
                cursor: loading ? 'wait' : 'pointer',
                fontWeight: 'bold',
                fontSize: '0.9rem'
              }}
            >
              Cancel
            </button>
          </div>
        </div>
        )}
      </div>
    </>
  );

  // The linked devices, with pause, chat and unlink.
  const linkedDevicesCard = (
    <>
      {/* Linked Devices (matches ZynkSync "Devices") */}
      {linkedUsers.length > 0 && (
        <div style={{
          background: '#1e1f29',
          padding: '15px',
          borderRadius: '6px',
          marginBottom: '20px',
          border: '1px solid #44475a'
        }}>
          {/* Collapsed by default on request (Matt, 2026-09-20): the device cards are
              tall and the folder sections below them are what people come here for. */}
          <div
            onClick={() => setShowLinkedDevices(v => !v)}
            style={{ color: '#ffb86c', fontWeight: 'bold', fontSize: '0.95rem', marginBottom: showLinkedDevices ? '10px' : 0, cursor: 'pointer', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}
          >
            <span><Icon name="link" /> Linked Devices ({linkedUsers.length})</span>
            <span style={{ fontSize: '0.8rem' }}>{showLinkedDevices ? '▼' : '▶'}</span>
          </div>
          {showLinkedDevices && linkedUsers.map(user => (
            <div
              key={user.user_id}
              style={{
                padding: '12px',
                background: '#282a36',
                borderRadius: '4px',
                marginBottom: '8px',
                border: '1px solid #50fa7b'
              }}
            >
              <div style={{ marginBottom: '8px' }}>
                <div style={{ fontSize: '0.95rem', color: '#f8f8f2', fontWeight: 'bold', marginBottom: '2px' }}>
                  {user.device_name || user.device_id.slice(0, 12)}
                </div>
                <div style={{ fontSize: '0.9rem', color: user.is_online ? '#50fa7b' : '#ff5555', fontWeight: 'bold', marginBottom: '4px' }}>
                  ● {user.is_online ? 'Online' : 'Offline'}
                </div>
                <div style={{ fontSize: '0.8rem', color: '#9aa5c4' }}>
                  Linked: {new Date(user.linked_at).toLocaleDateString()}
                </div>
                {!user.is_online && user.last_seen_at && (
                  <div style={{ fontSize: '0.75rem', color: '#ff5555', marginTop: '4px' }}>
                    Last seen: {new Date(user.last_seen_at).toLocaleString()}
                  </div>
                )}
                {user.needs_relink && (
                  <div style={{ fontSize: '0.8rem', color: '#ffb86c', fontWeight: 'bold', marginTop: '6px' }}>
                    Link again: this device was linked by an older Zynkbot. Unlink it here and on the other device, then link the two again.
                  </div>
                )}
              </div>
              {user.is_paused && (
                <div style={{ fontSize: '0.8rem', color: '#ffb86c', fontWeight: 'bold', marginBottom: '6px' }}>
                  ⏸ Link paused — chat and file sharing are suspended
                </div>
              )}
              <div style={{ display: 'flex', gap: '8px' }}>
                <button
                  onClick={() => !user.is_paused && handleOpenChat(user)}
                  disabled={loading || user.is_paused}
                  style={{
                    padding: '6px 14px',
                    background: user.is_paused ? '#44475a' : '#bd93f9',
                    color: user.is_paused ? '#6272a4' : '#282a36',
                    border: 'none',
                    borderRadius: '4px',
                    cursor: loading || user.is_paused ? 'not-allowed' : 'pointer',
                    fontSize: '0.85rem',
                    fontWeight: 'bold',
                    flex: 1
                  }}
                >
                  <Icon name="chat" /> Chat{!user.is_paused && unreadCounts[user.device_id] > 0 && ` (${unreadCounts[user.device_id]})`}
                </button>
                <button
                  onClick={() => handleTogglePause(user.device_id, user.is_paused)}
                  disabled={loading}
                  style={{
                    padding: '6px 14px',
                    background: user.is_paused ? '#50fa7b' : '#ffb86c',
                    color: '#282a36',
                    border: 'none',
                    borderRadius: '4px',
                    cursor: loading ? 'wait' : 'pointer',
                    fontSize: '0.85rem',
                    fontWeight: 'bold',
                    flex: 1
                  }}
                >
                  {user.is_paused ? '▶ Resume' : '⏸ Pause'}
                </button>

                <button
                  onClick={() => handleUnlinkUser(user.device_id)}
                  disabled={loading}
                  style={{
                    padding: '6px 14px',
                    background: '#ff5555',
                    color: '#f8f8f2',
                    border: 'none',
                    borderRadius: '4px',
                    cursor: loading ? 'wait' : 'pointer',
                    fontSize: '0.85rem',
                    fontWeight: 'bold',
                    flex: 1
                  }}
                >
                  <Icon name="close" /> Unlink
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </>
  );

  // What this device shows the others.
  const ownFiles = (
    <>
      {/* Android: the phone's own Zynkbot folder. Named for where its files come from
          (shareNames.js; "share folder" was read as one folder two people share). */}
      {isAndroid && (
        <div style={{ marginBottom: '20px' }}>
          <div style={{ color: '#f8f8f2', fontWeight: 'bold', fontSize: '0.9rem', marginBottom: '8px' }}>
            <Icon name="folderShut" /> {OWN_FILES} <span style={{ color: '#9aa5c4', fontWeight: 'normal' }}>({OWN_FILES_NOTE})</span>
          </div>
          <div style={{
            background: '#1e1f29',
            border: '1px solid #44475a',
            borderRadius: '6px',
            padding: '12px',
            marginBottom: '10px',
            fontSize: '0.85rem',
            color: '#9aa5c4',
            lineHeight: '1.6'
          }}>
            This phone has a folder of its own named Zynkbot. Your linked devices can see what is in it, and a file you save from one of them lands in it. Your Files app shows it as Zynkbot. To put a file in it, use the Share button in any app and pick Zynkbot, or tap Open below and then Add Files.

          </div>
          <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
            {/* The in-app list, with "→ Models" on .gguf files. The old "Open folder" button
                handed off to the phone's Files app, which has no such button; removed
                (Matt, 2026-10-24). */}
            {sharedDirs.length > 0 && (
              <button
                onClick={() => {
                  const own = sharedDirs.find(d => d.share_name === 'ZynkbotShare') || sharedDirs[0];
                  setBrowserShare({ shareId: own.id, deviceId: own.device_id, shareName: OWN_FILES });
                }}
                style={{
                  flex: 1,
                  padding: '10px',
                  background: '#6272a4',
                  border: 'none',
                  borderRadius: '4px',
                  color: '#f8f8f2',
                  fontSize: '0.9rem',
                  fontWeight: 'bold',
                  cursor: 'pointer'
                }}
              >
                <Icon name="copy" /> Open {OWN_FILES}
              </button>
            )}
          </div>
        </div>
      )}

      {/* Show a folder to the linked devices (desktop only) */}
      {!isAndroid && (
        <div style={{ marginBottom: '20px' }}>
          <label style={{ display: 'block', color: '#f8f8f2', fontSize: '0.9rem', marginBottom: '5px' }}>
            <strong><Icon name="folderShut" /> Show a folder to your linked devices:</strong> <span style={{ color: '#9aa5c4', fontWeight: 'normal' }}>name it, pick the folder, tap Show.</span>
          </label>
          <input
            type="text"
            value={newShareName}
            onChange={(e) => setNewShareName(e.target.value)}
            placeholder="A name for the folder (e.g., MyDocuments)"
            style={{
              width: '100%',
              padding: '8px',
              marginBottom: '8px',
              background: '#1e1f29',
              border: '1px solid #44475a',
              borderRadius: '4px',
              color: '#f8f8f2',
              fontSize: '0.9rem',
              boxSizing: 'border-box'
            }}
          />
          <div style={{ display: 'flex', gap: '8px' }}>
            <input
              type="text"
              value={newDirPath}
              onChange={(e) => setNewDirPath(e.target.value)}
              placeholder="e.g., C:\MyFiles or /home/user/files"
              style={{
                flex: 1,
                padding: '8px',
                background: '#1e1f29',
                border: '1px solid #44475a',
                borderRadius: '4px',
                color: '#f8f8f2',
                fontSize: '0.9rem'
              }}
            />
            <button
              onClick={() => handleShareDirectory()}
              disabled={loading || !newDirPath.trim() || !newShareName.trim()}
              style={{
                padding: '8px 16px',
                background: '#8be9fd',
                color: '#282a36',
                border: 'none',
                borderRadius: '4px',
                cursor: loading ? 'wait' : 'pointer',
                fontWeight: 'bold',
                fontSize: '0.9rem',
                opacity: (!newDirPath.trim() || !newShareName.trim() || loading) ? 0.5 : 1
              }}
            >
              Show
            </button>
          </div>
        </div>
      )}

      {/* This device's folders (desktop only — Android shows its one folder above) */}
      {!isAndroid && <div style={{ marginBottom: '15px' }}>
        <div style={{ color: '#f8f8f2', fontWeight: 'bold', marginBottom: '8px', fontSize: '0.9rem' }}>
          <Icon name="folder" /> {OWN_FILES} ({sharedDirs.length} {sharedDirs.length === 1 ? 'folder' : 'folders'})
        </div>
        {sharedDirs.length === 0 ? (
          <div style={{ color: '#9aa5c4', fontSize: '0.85rem', padding: '10px' }}>
            No folder of this device is shown to your linked devices yet. Name one above and tap Show.
          </div>
        ) : (
          <div>
            {sharedDirs.map((dir) => {
              return (
                <div
                  key={dir.id}
                  style={{
                    background: '#1e1f29',
                    padding: '10px',
                    borderRadius: '4px',
                    marginBottom: '8px',
                    fontSize: '0.85rem'
                  }}
                >
                  <div style={{ marginBottom: '8px' }}>
                    <div style={{ color: '#f8f8f2', fontWeight: 'bold', marginBottom: '2px' }}>
                      {dir.share_name || dir.local_path}
                    </div>
                    {!isAndroid && (
                      <div style={{ color: '#9aa5c4', fontSize: '0.8rem' }}>
                        {dir.local_path}
                      </div>
                    )}
                    <div style={{ color: '#9aa5c4', fontSize: '0.8rem', marginBottom: '8px' }}>
                      Shown since {new Date(dir.created_at).toLocaleDateString()}
                    </div>
                    <div style={{ display: 'flex', gap: '6px' }}>
                      <button
                        onClick={() => setBrowserShare({ shareId: dir.id, deviceId: dir.device_id, shareName: fileListTitle(OWN_FILES, dir.share_name || dir.local_path) })}
                        style={{
                          padding: '4px 10px',
                          background: '#8be9fd',
                          color: '#282a36',
                          border: 'none',
                          borderRadius: '4px',
                          cursor: 'pointer',
                          fontSize: '0.8rem',
                          fontWeight: 'bold'
                        }}
                      >
                        <Icon name="folder" /> Browse Files
                      </button>
                      <button
                        onClick={() => handleRescanDirectory(dir.id, dir.share_name)}
                        disabled={loading}
                        style={{
                          padding: '4px 10px',
                          background: '#50fa7b',
                          color: '#282a36',
                          border: 'none',
                          borderRadius: '4px',
                          cursor: loading ? 'wait' : 'pointer',
                          fontSize: '0.8rem',
                          fontWeight: 'bold',
                          opacity: loading ? 0.5 : 1
                        }}
                        title="Look in the folder for new files"
                      >
                        <Icon name="sync" /> Rescan
                      </button>
                      {!isAndroid && (
                        <button
                          onClick={() => handleUnshareDirectory(dir.id)}
                          disabled={loading}
                          style={{
                            padding: '4px 10px',
                            background: '#ff5555',
                            color: '#f8f8f2',
                            border: 'none',
                            borderRadius: '4px',
                            cursor: 'pointer',
                            fontSize: '0.8rem'
                          }}
                        >
                          Stop showing
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>}
    </>
  );

  // What the linked devices show this one.
  const remoteFiles = (
    <>
      {/* The linked devices' folders */}
      <div style={{ marginBottom: '15px' }}>
        <div style={{ color: '#f8f8f2', fontWeight: 'bold', marginBottom: '8px', fontSize: '0.9rem' }}>
          <Icon name="folder" /> Files from linked devices ({remoteDirs.length})
        </div>
        {remoteDirs.length === 0 ? (
          <div style={{ color: '#9aa5c4', fontSize: '0.85rem', padding: '10px' }}>
            {linkedUsers.length === 0
              ? 'Nothing from a linked device yet. Link a device above and its files appear here.'
              : 'Nothing from a linked device yet. When a linked device shows a folder, its files appear here.'}
          </div>
        ) : (
          <div>
            {remoteDirs.map((dir) => {
              return (
                <div
                  key={dir.id}
                  style={{
                    background: '#1e1f29',
                    padding: '10px',
                    borderRadius: '4px',
                    marginBottom: '8px',
                    fontSize: '0.85rem',
                    border: '1px solid #bd93f9'
                  }}
                >
                  <div style={{ marginBottom: '8px' }}>
                    <div style={{ color: '#bd93f9', fontWeight: 'bold', marginBottom: '2px' }}>
                      {filesFrom(linkedUsers.find(u => u.device_id === dir.device_id)?.device_name || dir.device_id.substring(0, 8))}
                    </div>
                    <div style={{ color: '#9aa5c4', fontSize: '0.8rem' }}>
                      {dir.share_name || dir.local_path}
                    </div>
                    <div style={{ color: '#9aa5c4', fontSize: '0.8rem', marginBottom: '8px' }}>
                      Shown since {new Date(dir.created_at).toLocaleDateString()}
                    </div>
                    <button
                      onClick={() => setBrowserShare({ shareId: dir.id, deviceId: dir.device_id, shareName: fileListTitle(filesFrom(linkedUsers.find(u => u.device_id === dir.device_id)?.device_name || dir.device_id.substring(0, 8)), dir.share_name || dir.local_path) })}
                      style={{
                        padding: '4px 12px',
                        background: '#8be9fd',
                        color: '#282a36',
                        border: 'none',
                        borderRadius: '4px',
                        cursor: 'pointer',
                        fontSize: '0.8rem',
                        fontWeight: 'bold'
                      }}
                    >
                      <Icon name="folder" /> Browse Files
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </>
  );

  return (
    <div style={{ padding: '0 2px', marginBottom: '12px' }}>
      {/* No box of its own: the System Controls section already draws the card, and
          a second border inside it read as clutter and cost width on phones (2026-09-07). */}
      {/* What is ZynkLink — only shown before any devices are linked */}
      {linkedUsers.length === 0 && <div style={{
        background: '#1e1f29',
        padding: '12px 15px',
        borderRadius: '6px',
        marginBottom: '16px',
        border: '1px solid #44475a',
        fontSize: '0.83rem',
        color: '#9aa5c4',
        lineHeight: '1.6'
      }}>
        <strong style={{ color: '#f1fa8c' }}>ZynkLink</strong> lets you browse and download files from another Zynkbot device on your local network, and chat directly between devices via ZChat. Unlike ZynkSync, it does <em>not</em> merge memories — it only shares files and enables messaging.
        <div style={{ marginTop: '8px', color: '#9aa5c4' }}>
          <strong style={{ color: '#bd93f9' }}>To link two devices:</strong>
          <ol style={{ marginTop: '4px', marginBottom: '0', paddingLeft: '18px' }}>
            <li>On <em>this</em> device: click <strong>Generate Code</strong> and share the code with the other device</li>
            <li>On the <em>other</em> device: open ZynkLink, click <strong>Link to Device</strong>, and enter the code</li>
            <li>Both devices will appear in each other's linked device list, and each can see the files the other shows it</li>
          </ol>
        </div>
      </div>}

      {/* Top control row */}
      <div style={{ display: 'flex', gap: '10px', marginBottom: '15px' }}>
        <button
          onClick={handleRefresh}
          disabled={loading || refreshState === 'busy'}
          aria-live="polite"
          style={{
            flex: 1,
            padding: '8px 16px',
            background: refreshState === 'done' ? '#1e3a1e' : '#6272a4',
            color: refreshState === 'done' ? '#50fa7b' : '#f8f8f2',
            border: 'none',
            borderRadius: '4px',
            cursor: loading || refreshState === 'busy' ? 'wait' : 'pointer',
            fontSize: '0.85rem',
            fontWeight: 'bold',
            transition: 'all 0.2s',
            opacity: loading ? 0.5 : 1
          }}
          title="Refresh linked device list"
        >
          {refreshState === 'busy' ? '🔄 Refreshing...' : refreshState === 'done' ? '✓ Refreshed' : '🔄 Refresh'}
        </button>
        <button
          onClick={onOpenUserIdentity}
          style={{
            flex: 1,
            padding: '8px 16px',
            background: '#bd93f9',
            color: '#282a36',
            border: 'none',
            borderRadius: '4px',
            cursor: 'pointer',
            fontSize: '0.85rem',
            fontWeight: 'bold',
            transition: 'all 0.2s'
          }}
          onMouseOver={(e) => e.target.style.background = '#a97ff5'}
          onMouseOut={(e) => e.target.style.background = '#bd93f9'}
          title="Manage your identity"
        >
          <Icon name="user" /> Identity
        </button>
      </div>

      {/* The order (Matt, 2026-12-29: "We have generate code permanently open at the top, but
          you're only going to ever need to use that once ... where you would look at your
          files probably first, and then other people's devices and shared files second").
          Before any device is linked, linking comes first: it is the one thing to do here.
          After that the files lead, and the two code cards wait behind one closed line. */}
      {linkedUsers.length === 0 ? (
        <>
          {pairingCards}
          {ownFiles}
          {remoteFiles}
        </>
      ) : (
        <>
          {ownFiles}
          {remoteFiles}
          {linkedDevicesCard}
          <button
            type="button"
            aria-expanded={showPairing}
            onClick={() => setShowPairing((v) => !v)}
            style={{ width: '100%', background: '#1e1f29', border: '1px solid #44475a', borderRadius: '6px', padding: '12px 15px', marginBottom: showPairing ? '12px' : '20px', color: '#ffb86c', fontWeight: 'bold', fontSize: '0.95rem', cursor: 'pointer', display: 'flex', justifyContent: 'space-between', alignItems: 'center', textAlign: 'left' }}
          >
            <span><Icon name="key" /> Link another device</span>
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
          background: message.includes('✓') ? '#1e3a1e' : '#3a1e1e',
          border: `1px solid ${message.includes('✓') ? '#50fa7b' : '#ff5555'}`,
          borderRadius: '4px',
          color: message.includes('✓') ? '#50fa7b' : '#ff5555',
          fontSize: '0.9rem'
        }}>
          {message}
        </div>
      )}

      {/* ZChat Modal */}
      {chatDevice && (
        <ZChatModal
          isOpen={!!chatDevice}
          onClose={() => { setChatDevice(null); fetchUnreadCounts(); }}
          apiBaseUrl={apiBaseUrl}
          device={chatDevice}
          currentDeviceId={localDeviceId}
        />
      )}

      {/* File Browser Modal */}
      {browserShare && (
        <ZynkFileBrowserModal
          isOpen={!!browserShare}
          onClose={() => setBrowserShare(null)}
          shareId={browserShare.shareId}
          deviceId={browserShare.deviceId}
          shareName={browserShare.shareName}
          userId={userId}
          localDeviceId={localDeviceId}
        />
      )}
    </div>
  );
}
