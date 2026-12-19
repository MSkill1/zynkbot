import React, { useState, useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open as openFileDialog } from '@tauri-apps/plugin-dialog';
import { SEAL_EXPLAINED, SEALED_ON_PHONE, SAVE_ON_PHONE, SEND_IT, checkLine, savedLine, savedOnPhoneLine } from '../utils/sealedCopy';

// "Export a sealed copy" at the foot of an opened conversation in Conversation History, and
// "Check a sealed copy" beside it (Matt, 2026-12-09; the sealing itself is seal.rs, October).
// On a computer the file is written to Documents/Zynkbot/seals. On a phone the app keeps
// nothing: the phone's Zynkbot folder is one that linked devices can see, and a sealed
// conversation goes only where the person puts it. So the phone offers two things to do with
// the sealed file (Matt, 2026-12-18): Save on this phone, which opens Android's own Save
// screen where the person picks the folder, and Send it, the system's share sheet. Until then
// there was the share sheet alone, and on his phone it had no folder to save in.
//
// What a press brings is shown directly under the button that was pressed, and brought into
// view. The block sits at the very foot of the conversation, and opening it stops with its
// last line at the bottom edge of the screen; the two buttons were first drawn under that last
// line, so on the phone they were below the edge (Matt, 2026-12-18: "it just flashed and
// didn't bring up a selection for send or save"; the log showed the copy sealed three times).
export default function SealedCopy({ sessionId, userId }) {
  const [busy, setBusy] = useState(false);
  // What Export a sealed copy, Save on this phone and Send it said.
  const [note, setNote] = useState('');
  // What Check a sealed copy said: it has its own line, under its own link.
  const [checked, setChecked] = useState('');
  const [folder, setFolder] = useState('');
  const blockRef = useRef(null);
  const exportedRef = useRef(null);
  const checkedRef = useRef(null);
  // On a phone: the sealed file, held by the page until the person leaves the conversation,
  // so it can be saved and sent both.
  const [sealed, setSealed] = useState(null);
  const onPhone = !!window.AndroidPaths;

  useEffect(() => { setNote(''); setChecked(''); setFolder(''); setSealed(null); }, [sessionId]);

  // The whole block first: what a press brings makes it longer, and where it fits on the screen
  // nothing of it should be pushed below the edge (the Check link, when a copy was sealed).
  // Then the new lines themselves, which win on a screen too small to show all of it.
  const intoView = (el) => {
    const show = () => {
      try {
        blockRef.current?.scrollIntoView?.({ block: 'nearest' });
        el?.scrollIntoView?.({ block: 'nearest' });
      } catch (_) {}
    };
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(show); else show();
  };
  useEffect(() => { if (note || sealed) intoView(exportedRef.current); }, [note, sealed]);
  useEffect(() => { if (checked) intoView(checkedRef.current); }, [checked]);

  const sendIt = (made) => {
    const sent = window.AndroidPaths?.shareTextFile
      && window.AndroidPaths.shareTextFile(made.file_name, made.text, 'application/json', 'Sealed copy of a conversation');
    setNote(sent ? '✓ Sealed. Choose where to send it.' : '✗ The sealed copy could not be handed to the share sheet.');
  };

  const saveIt = async (made) => {
    try {
      const name = await new Promise((resolve, reject) => {
        window.__zsvResolve = resolve;
        window.__zsvReject = reject;
        if (!window.AndroidPaths.saveTextFile(made.file_name, made.text)) {
          window.__zsvResolve = null; window.__zsvReject = null;
          reject('failed');
        }
      });
      setNote(savedOnPhoneLine(name));
    } catch (e) {
      // Backing out of the Save screen is not an error: the two buttons are still there.
      setNote(e === 'cancelled' ? SEALED_ON_PHONE : '✗ The sealed copy could not be saved there.');
    }
  };

  const exportCopy = async () => {
    setBusy(true); setNote(''); setFolder(''); setSealed(null);
    try {
      const made = await invoke('seal_thread', { sessionId, userId });
      if (made.text) {
        // The two buttons, where the phone's side of the app has the Save screen; else the
        // share sheet at once, as before.
        if (window.AndroidPaths?.saveTextFile) { setSealed(made); setNote(SEALED_ON_PHONE); }
        else sendIt(made);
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
    setChecked('');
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
      setChecked(checkLine(verdict));
    } catch (e) {
      if (e !== 'cancelled') setChecked('✗ ' + e);
    }
  };

  const showFolder = async () => {
    try { await invoke('open_external_folder', { path: folder }); } catch (e) { setNote('✗ ' + e); }
  };

  const quiet = { background: 'none', border: 'none', color: '#8be9fd', fontSize: '0.75rem', cursor: 'pointer', padding: 0, textDecoration: 'underline' };
  // The two things to do with a sealed file on a phone: buttons that look like buttons.
  const choice = { background: 'none', border: '1px solid #8be9fd', color: '#8be9fd', fontSize: '0.85rem', padding: '8px 14px', borderRadius: '4px', cursor: 'pointer' };

  const said = (text) => ({ margin: '8px 0 0', color: text.startsWith('✗') ? '#ff5555' : '#50fa7b', fontSize: '0.8rem', lineHeight: 1.5, textAlign: 'left', wordBreak: 'break-word' });

  return (
    <div ref={blockRef} style={{ margin: '24px 0 12px', padding: '14px 4px 0', borderTop: '1px solid #44475a', textAlign: 'center' }}>
      <button
        onClick={exportCopy}
        disabled={busy}
        style={{ background: 'none', border: '1px solid #8be9fd', color: '#8be9fd', fontSize: '0.8rem', padding: '6px 14px', borderRadius: '4px', cursor: busy ? 'default' : 'pointer' }}
      >
        {busy ? 'Sealing…' : 'Export a sealed copy'}
      </button>
      {(note || sealed) && (
        <div ref={exportedRef} data-testid="sealed-result">
          {note && (
            <p role="status" style={said(note)}>
              {note}{' '}
              {folder && !onPhone && <button onClick={showFolder} style={quiet}>Show the folder</button>}
            </p>
          )}
          {sealed && (
            <p style={{ margin: '8px 0 0', display: 'flex', flexWrap: 'wrap', gap: '10px', justifyContent: 'flex-start' }}>
              <button onClick={() => saveIt(sealed)} style={choice}>{SAVE_ON_PHONE}</button>
              <button onClick={() => sendIt(sealed)} style={choice}>{SEND_IT}</button>
            </p>
          )}
        </div>
      )}
      <p style={{ margin: '10px 0 6px', color: '#9aa5c4', fontSize: '0.75rem', lineHeight: 1.5, textAlign: 'left' }}>
        {SEAL_EXPLAINED}
      </p>
      <p style={{ margin: '0 0 6px', textAlign: 'left' }}>
        <button onClick={checkCopy} style={quiet}>Check a sealed copy</button>
      </p>
      {checked && <p ref={checkedRef} role="status" data-testid="checked-result" style={said(checked)}>{checked}</p>}
    </div>
  );
}
