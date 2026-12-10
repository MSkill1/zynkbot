import React, { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open as openFileDialog } from '@tauri-apps/plugin-dialog';
import { SEAL_EXPLAINED, checkLine, savedLine } from '../utils/sealedCopy';

// "Export a sealed copy" at the foot of an opened conversation in Conversation History, and
// "Check a sealed copy" beside it (Matt, 2026-12-09; the sealing itself is seal.rs, October).
// On a computer the file is written to Documents/Zynkbot/seals. On a phone nothing is kept:
// the file goes to the system's share sheet, because the phone's Zynkbot folder is one that
// linked devices can see, and a sealed conversation goes only where the person sends it.
export default function SealedCopy({ sessionId, userId }) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  const [folder, setFolder] = useState('');
  const onPhone = !!window.AndroidPaths;

  useEffect(() => { setNote(''); setFolder(''); }, [sessionId]);

  const exportCopy = async () => {
    setBusy(true); setNote(''); setFolder('');
    try {
      const made = await invoke('seal_thread', { sessionId, userId });
      if (made.text) {
        const sent = window.AndroidPaths?.shareTextFile
          && window.AndroidPaths.shareTextFile(made.file_name, made.text, 'application/json', 'Sealed copy of a conversation');
        setNote(sent ? '✓ Sealed. Choose where to send it or save it.' : '✗ The sealed copy could not be handed to the share sheet.');
      } else {
        setNote(savedLine(made));
        setFolder(made.folder || '');
      }
    } catch (e) {
      setNote('✗ ' + e);
    } finally {
      setBusy(false);
    }
  };

  const pickOnPhone = () => new Promise((resolve, reject) => {
    window.__pickFilesResolve = resolve;
    window.__pickFilesReject = reject;
    window.AndroidPaths.pickDocuments();
  });

  const checkCopy = async () => {
    setNote(''); setFolder('');
    try {
      let verdict;
      if (onPhone) {
        const picked = await pickOnPhone();
        const first = Array.isArray(picked) ? picked[0] : picked;
        if (!first) return;
        verdict = await invoke('verify_seal_text', { text: window.AndroidPaths.readFileText(first) });
      } else {
        const path = await openFileDialog({ multiple: false, filters: [{ name: 'Sealed copy', extensions: ['json'] }] });
        if (!path) return;
        verdict = await invoke('verify_seal_file', { path: typeof path === 'string' ? path : path.path });
      }
      setNote(checkLine(verdict));
    } catch (e) {
      if (e !== 'cancelled') setNote('✗ ' + e);
    }
  };

  const showFolder = async () => {
    try { await invoke('open_external_folder', { path: folder }); } catch (e) { setNote('✗ ' + e); }
  };

  const quiet = { background: 'none', border: 'none', color: '#8be9fd', fontSize: '0.75rem', cursor: 'pointer', padding: 0, textDecoration: 'underline' };

  return (
    <div style={{ margin: '24px 0 12px', padding: '14px 4px 0', borderTop: '1px solid #44475a', textAlign: 'center' }}>
      <button
        onClick={exportCopy}
        disabled={busy}
        style={{ background: 'none', border: '1px solid #8be9fd', color: '#8be9fd', fontSize: '0.8rem', padding: '6px 14px', borderRadius: '4px', cursor: busy ? 'default' : 'pointer' }}
      >
        {busy ? 'Sealing…' : 'Export a sealed copy'}
      </button>
      <p style={{ margin: '10px 0 6px', color: '#9aa5c4', fontSize: '0.75rem', lineHeight: 1.5, textAlign: 'left' }}>
        {SEAL_EXPLAINED}
      </p>
      <p style={{ margin: '0 0 6px', textAlign: 'left' }}>
        <button onClick={checkCopy} style={quiet}>Check a sealed copy</button>
      </p>
      {note && (
        <p role="status" style={{ margin: '8px 0 0', color: note.startsWith('✗') ? '#ff5555' : '#50fa7b', fontSize: '0.8rem', lineHeight: 1.5, textAlign: 'left', wordBreak: 'break-word' }}>
          {note}{' '}
          {folder && !onPhone && <button onClick={showFolder} style={quiet}>Show the folder</button>}
        </p>
      )}
    </div>
  );
}
