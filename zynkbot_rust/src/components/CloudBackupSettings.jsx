import React, { useState, useEffect, useCallback, useRef } from "react";
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';
import { confirmDialog } from '../utils/confirmDialog';
import { BackupIntro, BackupSteps } from './BackupTutorial';
import ZynkBackupPanel from './ZynkBackupPanel';

const inputStyle = { padding: '8px', borderRadius: '4px', border: '1px solid #44475a', background: '#282a36', color: '#f8f8f2', fontSize: '0.85rem', width: '100%', boxSizing: 'border-box' };
const labelStyle = { fontSize: '0.8rem', color: '#8be9fd' };
const tutorialButton = { background: '#44475a', border: 'none', color: '#f8f8f2', fontSize: '0.82rem', padding: '8px 12px', borderRadius: '4px', cursor: 'pointer', minHeight: '38px', display: 'inline-flex', alignItems: 'center', gap: '6px' };

/**
 * Where the cloud backup goes: the Cloudflare R2 storage details. Lived at the bottom
 * of the API Keys window until 2026-10-25; moved into the Memory Manager, next to
 * Backup and Restore, where the backup itself is (Matt). The values are API keys to
 * the app (set_api_key / get_api_keys) so the existing push-to-devices path carries them.
 */
export default function CloudBackupSettings({ onShowKey, onClearAll, stamp, onZynk }) {
  const [endpoint, setEndpoint] = useState("");
  const [accessKey, setAccessKey] = useState("");
  const [secretKey, setSecretKey] = useState("");
  const [bucket, setBucket] = useState("zynkbot-backups");
  const [status, setStatus] = useState({ type: "idle", message: "" });
  const [nameCopied, setNameCopied] = useState(false);
  // The introduction (words on a screen that turn by themselves) and the written steps
  // (Matt, 2026-12-08). Both open from two buttons here, any time, since the storage is
  // set up once and the way is forgotten by the time it is needed again.
  const [showIntro, setShowIntro] = useState(false);
  const [showSteps, setShowSteps] = useState(false);
  // Storage of the person's own is no longer offered here (Matt, 2026-12-21, after signing
  // in to Zynk Backup and finding the Cloudflare boxes still under it: "can we just get rid
  // of that? All of the secret keys and stuff?"). Until that day its settings sat behind a
  // closed line, "Advanced: other storage". The boxes are drawn only where they are what a
  // Backup pressed now would use: on a device that has them filled in and is not signed in
  // to Zynk Backup, and in a build that has no Zynk Backup at all.
  // Goes up when the introduction's closing button is pressed before Zynk Backup has
  // opened: the greyed box then shows its sign-in.
  const [askSignIn, setAskSignIn] = useState(0);
  // True once Cloudflare has taken the key: at Save, or already so when the panel opened.
  const [works, setWorks] = useState(false);
  // What ZynkBackupPanel found: the service exists (offered), this device is signed in to
  // it, and a backup can be stored there (on). While signed in, backups go there, and
  // storage of the person's own is neither used nor shown. `onZynk` tells the window
  // around this panel, whose key window words a passphrase differently then.
  const [zynk, setZynk] = useState({ offered: false, payHere: false, signedIn: false, on: false });
  const tell = useRef(onZynk);
  tell.current = onZynk;
  // `found`: the panel has answered. Until then nothing of the storage of one's own is
  // drawn: a signed-in device asks the service first, and the boxes stood there meanwhile.
  const zynkFound = useCallback((z) => { setZynk({ ...z, found: true }); tell.current?.(z); }, []);

  // Cloudflare's own rule for a bucket name (developers.cloudflare.com/r2/buckets/create-buckets):
  // lower-case letters, numbers and hyphens, 3 to 63 characters, not starting or ending with a
  // hyphen. Checked here so the mismatch is caught in the app, not on the Cloudflare page
  // (Matt's father, 2026-11-12).
  const BUCKET_RULE = /^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$/;

  const load = async () => {
    try {
      const keys = await invoke('get_api_keys');
      if (keys.R2_ENDPOINT) setEndpoint(keys.R2_ENDPOINT);
      if (keys.R2_ACCESS_KEY_ID) setAccessKey(keys.R2_ACCESS_KEY_ID);
      if (keys.R2_SECRET_ACCESS_KEY) setSecretKey(keys.R2_SECRET_ACCESS_KEY);
      if (keys.R2_BUCKET) setBucket(keys.R2_BUCKET);
      return Boolean(keys.R2_ENDPOINT && keys.R2_ACCESS_KEY_ID && keys.R2_SECRET_ACCESS_KEY);
    } catch (e) { console.debug('[Cloud backup] load:', e); return null; }
  };
  useEffect(() => {
    // The introduction plays by itself once: the first time Storage is opened on a device
    // with no backup storage set up. After that it is the button's.
    load().then(async (setUp) => {
      if (setUp) setWorks(true);
      // A device that is signed in to Zynk Backup (a paired device signed it in) has its
      // backup arranged already: the introduction is not played at it.
      const elsewhere = await invoke('get_r2_config_status').then((r) => Boolean(r?.zynk)).catch(() => false);
      try {
        if (setUp === false && !elsewhere && !localStorage.getItem('zynk_backup_intro_seen')) {
          localStorage.setItem('zynk_backup_intro_seen', '1');
          setShowIntro(true);
        }
      } catch (_) { /* no storage: the buttons are still there */ }
    });
    let unlisten;
    listen('api-keys-updated', () => { load(); }).then(fn => { unlisten = fn; }).catch(() => {});
    return () => { if (typeof unlisten === 'function') unlisten(); };
  }, []);

  const save = async () => {
    if (!endpoint.trim() || !accessKey.trim() || !secretKey.trim()) {
      setStatus({ type: 'error', message: 'Endpoint, Access Key ID, and Secret Key are required.' });
      return;
    }
    const bucketName = bucket.trim() || 'zynkbot-backups';
    if (!BUCKET_RULE.test(bucketName)) {
      setStatus({ type: 'error', message: 'Bucket name: Cloudflare takes only lower-case letters, numbers and hyphens, 3 to 63 characters, not starting or ending with a hyphen.' });
      return;
    }
    setStatus({ type: 'saving', message: 'Saving…' });
    try {
      const vals = {
        R2_ENDPOINT: endpoint.trim(),
        R2_ACCESS_KEY_ID: accessKey.trim(),
        R2_SECRET_ACCESS_KEY: secretKey.trim(),
        R2_BUCKET: bucketName,
      };
      for (const [k, v] of Object.entries(vals)) {
        await invoke('set_api_key', { key: k, value: v });
      }
      // Try the key before calling it saved or offering it to the other devices: a token made
      // read-only went to every device and stopped all their backups (KI-148, 2026-12-08).
      setStatus({ type: 'saving', message: 'Trying the key with Cloudflare…' });
      try { await invoke('check_r2_key'); }
      catch (err) { setWorks(false); setStatus({ type: 'error', message: `Saved, but the key does not work yet. ${err}` }); return; }
      setStatus({ type: 'ok', message: 'Saved!' });
      setWorks(true);
      setTimeout(() => setStatus({ type: 'idle', message: '' }), 3000);
      // Offer to push to paired devices
      try {
        const peers = await invoke('get_zynksync_peers');
        const onlinePeers = (peers || []).filter(p => p.is_online);
        if (onlinePeers.length > 0) {
          const confirmed = await confirmDialog(
            `Send these backup storage details to your ${onlinePeers.length} other device${onlinePeers.length > 1 ? 's' : ''}?\n\n` +
            `They travel encrypted, device to device, and never touch the internet.`
          );
          if (confirmed) {
            for (const [k, v] of Object.entries(vals)) {
              await invoke('propagate_api_key', { key: k, value: v });
            }
          }
        }
      } catch (e) {
        console.debug('[Cloud backup] propagation skipped:', e);
      }
    } catch (err) {
      setStatus({ type: 'error', message: String(err) });
    }
  };

  const configured = Boolean(endpoint && accessKey && secretKey);
  // "Set up" means a backup pressed now has somewhere to go: Zynk Backup with a
  // subscription that takes it while signed in, the person's own storage otherwise.
  const arranged = zynk.signedIn ? zynk.on : configured;
  // Before Zynk Backup opens to everyone a beta tester can use it free, so the page is
  // then laid out as where it is offered: the introduction is about Zynk Backup, and
  // storage of one's own is not offered (Matt, 2026-12-21: a tester should "get their
  // code, and start using backup immediately without friction"; the page had led a new
  // tester to the ten-minute setup at Cloudflare). A device with storage of its own
  // filled in shows it until it is signed in to Zynk Backup.
  const soon = !zynk.offered && Boolean(zynk.soon);
  const ownOpen = showSteps || (Boolean(zynk.found) && ((!zynk.offered && !soon) || (configured && !zynk.signedIn)));

  // The three boxes for what Cloudflare shows: in the panel, and on the steps' fifth page.
  const keyBoxes = (
    <>
      <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
        <label style={labelStyle}>Endpoint URL</label>
        <input type="text" value={endpoint} onChange={e => setEndpoint(e.target.value)} placeholder="https://<account-id>.r2.cloudflarestorage.com" style={inputStyle} />
      </div>
      <div style={{ display: 'flex', gap: '10px' }}>
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <label style={labelStyle}>Access Key ID</label>
          <input type="text" value={accessKey} onChange={e => setAccessKey(e.target.value)} placeholder="Access Key ID" style={inputStyle} />
        </div>
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <label style={labelStyle}>Secret Access Key</label>
          <input type="password" value={secretKey} onChange={e => setSecretKey(e.target.value)} placeholder="Secret Access Key" style={inputStyle} />
        </div>
      </div>
    </>
  );
  const saveButton = (
    <button onClick={save}
      style={{ padding: '8px 20px', borderRadius: '4px', border: 'none', background: status.type === 'ok' ? '#50fa7b' : '#6272a4', color: status.type === 'ok' ? '#282a36' : '#fff', cursor: 'pointer', fontWeight: 'bold', whiteSpace: 'nowrap', minHeight: '36px' }}>
      {status.type === 'saving' ? 'Saving…' : status.type === 'ok' ? '✓ Saved' : 'Save'}
    </button>
  );
  const statusLine = status.message && status.type !== 'ok' && (
    <div style={{ fontSize: '0.8rem', color: status.type === 'error' ? '#ff5555' : '#6272a4' }}>{status.message}</div>
  );

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '10px', background: '#282a36', border: '1px solid #44475a', borderRadius: '8px', padding: '12px' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' }}>
        <strong style={{ color: '#f8f8f2', fontSize: '0.95rem' }}><Icon name="cloud" /> Backup storage</strong>
        <span style={{ fontSize: '0.75rem', padding: '2px 7px', borderRadius: '10px', background: arranged ? '#1a3a1a' : '#3a2a1a', color: arranged ? '#50fa7b' : '#ffb86c' }}>
          {arranged ? 'Set up' : 'Not set up'}
        </span>
        {!zynk.offered && <span style={{ fontSize: '0.72rem', background: '#1a3a1a', color: '#50fa7b', border: '1px solid #50fa7b44', padding: '2px 7px', borderRadius: '10px' }}>Free Beta</span>}
      </div>
      <div style={{ fontSize: '0.82rem', color: '#9aa5c4', lineHeight: 1.5 }}>
        <b style={{ color: '#f8f8f2' }}>Backup</b> copies every memory on this device to the cloud. <b style={{ color: '#f8f8f2' }}>Restore</b> brings a backup back onto this device, or onto a new one; memories already here are kept, and a memory you deleted after the backup was made stays deleted.
      </div>
      <ZynkBackupPanel onChange={zynkFound} stamp={stamp} askSignIn={askSignIn} />
      <div style={{ fontSize: '0.82rem', color: '#9aa5c4', lineHeight: 1.5 }}>
        Backups are encrypted before they leave this device, with a key that stays on your own devices.
        {zynk.found && !zynk.offered && (zynk.soon
          ? <>{' '}Zynk Backup, where ContainAI keeps the backup for you, is not open yet. Beta testers can use it now for free.</>
          : <>{' '}They are stored in a Cloudflare R2 bucket of your own: a free account, set up once, in about ten minutes.</>)}
        <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', marginTop: '8px' }}>
          <button onClick={() => setShowIntro(true)} title="A short introduction: what the backup is and why to have one" style={tutorialButton}>
            <Icon name="play" /> Play the introduction
          </button>
          {ownOpen && (
            <button onClick={() => setShowSteps(true)} title="The written steps for setting it up in Cloudflare, one at a time" style={tutorialButton}>
              <Icon name="notes" /> Setup steps
            </button>
          )}
        </div>
      </div>
      {ownOpen && (zynk.offered || soon) && (
        <div style={{ fontSize: '0.82rem', color: '#9aa5c4', lineHeight: 1.5 }}>
          Other storage: a Cloudflare R2 bucket you set up yourself.
        </div>
      )}
      {ownOpen && keyBoxes}
      {ownOpen && <div style={{ display: 'flex', alignItems: 'flex-end', gap: '10px' }}>
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <label style={labelStyle}>Bucket Name</label>
          <div style={{ display: 'flex', gap: '6px' }}>
            <input type="text" value={bucket} onChange={e => setBucket(e.target.value.toLowerCase().replace(/\s+/g, ''))} placeholder="zynkbot-backups" style={inputStyle} />
            <button onClick={async () => { try { await navigator.clipboard.writeText(bucket.trim() || 'zynkbot-backups'); setNameCopied(true); setTimeout(() => setNameCopied(false), 2000); } catch (_) {} }}
              title="Copy the bucket name to paste into Cloudflare"
              style={{ padding: '0 10px', borderRadius: '4px', border: '1px solid #44475a', background: '#282a36', color: '#f8f8f2', cursor: 'pointer', fontSize: '0.8rem', whiteSpace: 'nowrap' }}>
              {nameCopied ? '✓ Copied' : '📋 Copy'}
            </button>
          </div>
        </div>
        {!showSteps && saveButton}
      </div>}
      <div style={{ display: 'flex', gap: '10px', alignItems: 'flex-start', borderTop: '1px solid #44475a', paddingTop: '10px' }}>
        <div style={{ flex: 1, fontSize: '0.8rem', color: '#9aa5c4', lineHeight: 1.5 }}>
          <b style={{ color: '#ffb86c' }}>The key.</b> Every backup is locked with one key that your paired devices share among themselves, so day to day you never touch it. Save it somewhere safe anyway: if you lose every device, or set up a new one without pairing it to an old one, that key is the only way to open the backup.
        </div>
        {onShowKey && (
          <button onClick={onShowKey} title="Show the encryption key so you can store it somewhere safe"
            style={{ background: '#ffb86c', border: 'none', color: '#282a36', fontSize: '0.8rem', fontWeight: 'bold', padding: '8px 12px', borderRadius: '4px', cursor: 'pointer', whiteSpace: 'nowrap', minHeight: '40px', flexShrink: 0 }}>
            <Icon name="key" /> Key
          </button>
        )}
      </div>
      {onClearAll && (
        <div style={{ display: 'flex', gap: '10px', alignItems: 'center', borderTop: '1px solid #44475a', paddingTop: '10px' }}>
          <div style={{ flex: 1, fontSize: '0.8rem', color: '#9aa5c4', lineHeight: 1.5 }}>
            Delete every memory, on this device and on your paired devices. A backup does not bring them back. It asks twice first.
          </div>
          <button onClick={onClearAll}
            style={{ background: 'none', border: '1px solid #ff5555', color: '#ff5555', fontSize: '0.8rem', padding: '8px 12px', borderRadius: '4px', cursor: 'pointer', whiteSpace: 'nowrap', minHeight: '40px', flexShrink: 0 }}>
            Clear All
          </button>
        </div>
      )}
      {!showSteps && statusLine}
      {/* Until the paid service opens, the introduction is the beta's: a tester who is signed in
          was shown "for $3 a month or $30 a year" under a box that says "This account is free."
          (Matt, 2026-12-21: "show the free beta screens instead"). Signed in, its last button
          only closes it. */}
      {showIntro && <BackupIntro hosted={zynk.offered && zynk.payHere} beta={soon || (zynk.signedIn && Boolean(zynk.beforeOpening))} onClose={() => setShowIntro(false)} onSteps={() => { setShowIntro(false); setShowSteps(true); }}
        onUse={soon ? () => { setShowIntro(false); setAskSignIn((n) => n + 1); } : undefined} />}
      {showSteps && (
        <BackupSteps
          hosted={zynk.offered}
          bucketName={bucket.trim() || 'zynkbot-backups'}
          onOpen={(url) => openUrl(url)}
          saved={works}
          onShowKey={onShowKey}
          onClose={() => setShowSteps(false)}
          fields={<div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>{keyBoxes}<div style={{ display: 'flex', justifyContent: 'flex-end' }}>{saveButton}</div>{statusLine}</div>}
        />
      )}
    </div>
  );
}
