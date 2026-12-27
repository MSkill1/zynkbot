import React, { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import ControlsPage from './ControlsPage';
import { reportFileName } from '../utils/reportThread';

const ISSUES_URL = 'https://github.com/MSkill1/zynkbot/issues/new';

// What a report begins with when the person checked "This is a security problem",
// whichever way it leaves the device: sent, saved as a file or copied.
export const SECURITY_MARK = 'Marked by the sender as a security problem.\n\n';

// "Report a problem": builds a plain-text report on the device (version, build,
// device, model backend, the user's description, optionally the last ten exchanges of
// the current conversation, and the last few hundred log lines with credentials masked
// and whatever they say of memories left out).
// Nothing is sent by itself. Once ContainAI's service is on the internet the window also
// offers "Send to ContainAI" (Matt, 2026-12-09: "that one might actually be important";
// built 2026-12-11): it sends the report shown on the page, and an address for an answer
// if the person types one, when they press it, and at no other time. Until the service
// has an address the button is not there and the window says what it always said.
// The person can always save it as a file (a computer writes it to
// Documents/Zynkbot/reports; a phone hands it to the share sheet) or copies it, and sends
// it themselves (Matt, 2026-12-09: "Maybe it should generate a text file instead of just
// a copy").
// One checkbox, "This is a security problem" (Matt, 2026-12-16: "put the security checkbox in
// Report a Problem"; one place to report, no second link). Checked, the report says so in its
// first line, Send tells the service so (its email is then titled as a security report, to be
// read first), and the button to the public GitHub issues is not shown: a security fault
// described in public is known to everyone before there is a fix.
export default function ReportProblemModal({ isOpen, onClose, context, threadText, backend }) {
  const [description, setDescription] = useState('');
  const [includeThread, setIncludeThread] = useState(false);
  const [includeWake, setIncludeWake] = useState(true);    // Hey Zynk log: wakes heard and why ignored (2026-10-24); on by default since a tester's wake-word report arrived without it (Matt, 2026-12-03)
  const [report, setReport] = useState('');
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(null);   // { note, folder } after "save as a file"
  const [canSend, setCanSend] = useState(false);   // the service has an address: "Send to ContainAI" is offered
  const [contact, setContact] = useState('');
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(false);
  const [security, setSecurity] = useState(false);
  const onPhone = !!window.AndroidPaths;

  useEffect(() => {
    if (!isOpen) return;
    setDescription(context ? `About this reply:\n"${context.slice(0, 300)}${context.length > 300 ? '…' : ''}"\n\n` : '');
    setIncludeThread(false);
    setReport('');
    setCopied(false);
    setError('');
    setSaved(null);
    setSent(false);
    setSending(false);
    setSecurity(false);
    let live = true;
    invoke('problem_report_can_send').then(v => { if (live) setCanSend(v === true); }).catch(() => { if (live) setCanSend(false); });
    return () => { live = false; };
  }, [isOpen, context]);

  if (!isOpen) return null;

  // The report as it leaves the device. The mark is put on here and not when the report is
  // built, so the box can be checked or cleared after Build report.
  const shown = security && report ? SECURITY_MARK + report : report;

  const deviceInfo = () => {
    try { if (window.AndroidPaths?.getDeviceInfo) return window.AndroidPaths.getDeviceInfo(); } catch (_) {}
    return navigator.userAgent;
  };

  const build = async () => {
    setBusy(true); setError(''); setSaved(null);
    try {
      const text = await invoke('build_problem_report', {
        description,
        device: deviceInfo(),
        backend: backend || '',
        thread: includeThread ? (threadText || '') : null,
        logLines: 300,
        includeWake,
      });
      setReport(text);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(shown);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (_) {
      setError('Could not copy. Select the text and copy it by hand.');
    }
  };

  // The report as a file. A phone keeps no copy of its own: the file goes to the share
  // sheet (email, Files, a messenger), since the phone's Zynkbot folder is one that linked
  // devices can see.
  const saveAsFile = async () => {
    setError('');
    const name = reportFileName();
    try {
      if (onPhone) {
        const sent = window.AndroidPaths.shareTextFile
          && window.AndroidPaths.shareTextFile(name, shown, 'text/plain', security ? 'Zynkbot security report' : 'Zynkbot problem report');
        if (sent) setSaved({ note: '✓ Choose where to send it or save it.', folder: '' });
        else setError('The report could not be handed to the share sheet. Copy it instead.');
      } else {
        const made = await invoke('save_problem_report', { fileName: name, text: shown });
        setSaved({ note: `✓ Saved as ${made.path}`, folder: made.folder || '' });
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const showFolder = async () => {
    try { await invoke('open_external_folder', { path: saved.folder }); } catch (e) { setError(String(e)); }
  };

  const openIssues = async () => {
    try { if (window.AndroidPaths?.openUrl && window.AndroidPaths.openUrl(ISSUES_URL)) return; } catch (_) {}
    try { await invoke('open_external_url', { url: ISSUES_URL }); return; } catch (_) {}
    window.open(ISSUES_URL, '_blank');
  };

  const send = async () => {
    if (!report || sending) return;
    setSending(true); setError(''); setSent(false);
    try {
      await invoke('send_problem_report', { report: shown, contact: contact.trim() || null, ...(security ? { security: true } : {}) });
      setSent(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  };

  const btn = {
    padding: '8px 14px', borderRadius: '6px', border: '1px solid #6272a4',
    background: 'rgba(98,114,164,0.25)', color: '#8be9fd', cursor: 'pointer', fontWeight: 600, fontSize: '0.85rem',
  };

  return (
    <ControlsPage icon="🧾" title="Report a problem" accent="#8be9fd" closeLabel="Close" zIndex={2000} onClose={onClose}>
      {/* The shared page shell (ui-redo, 2026-11-18). */}
        <p style={{ margin: '0 0 12px 0', color: '#9aa5c4', fontSize: '0.9rem', lineHeight: 1.5 }}>
          This builds a text report on your device: app version, build, device, the model in use,
          your description, and the last few hundred lines of Zynkbot's own log with any keys masked.
          What the log says of your memories is always left out.{' '}
          {canSend
            ? <>Nothing is sent unless you press Send. You can also {onPhone ? 'share it as a file' : 'save it as a file'} or copy it, and send it yourself.</>
            : <>Nothing is sent anywhere. You {onPhone ? 'share it as a file' : 'save it as a file'} or copy it, and send it yourself.</>}
        </p>

        <label style={{ display: 'block', fontSize: '0.85rem', color: '#9aa5c4', marginBottom: '4px' }}>
          What happened? What did you expect?
        </label>
        <textarea
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          rows={5}
          style={{ width: '100%', boxSizing: 'border-box', background: '#1e1f29', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '8px', fontSize: '0.9rem' }}
          placeholder="e.g. Said 'Hey Zynk, set a timer for two minutes'. It confirmed but no timer appeared."
        />

        <label style={{ display: 'flex', alignItems: 'center', gap: '8px', margin: '10px 0', fontSize: '0.85rem', color: '#f8f8f2' }}>
          <input type="checkbox" checked={includeThread} onChange={(e) => setIncludeThread(e.target.checked)} />
          Include the last ten exchanges of the current conversation
        </label>
        <label style={{ display: 'flex', alignItems: 'center', gap: '8px', margin: '10px 0', fontSize: '0.85rem', color: '#f8f8f2' }}>
          <input type="checkbox" checked={includeWake} onChange={(e) => setIncludeWake(e.target.checked)} />
          Include the Hey Zynk log (wakes it heard and why it ignored any; what you said is left out unless the box above is checked)
        </label>
        <label style={{ display: 'flex', alignItems: 'center', gap: '8px', margin: '10px 0', fontSize: '0.85rem', color: '#f8f8f2' }}>
          <input type="checkbox" checked={security} onChange={(e) => setSecurity(e.target.checked)} />
          This is a security problem
        </label>
        {security && (
          <p role="note" style={{ margin: '-4px 0 10px 28px', color: '#9aa5c4', fontSize: '0.8rem', lineHeight: 1.5 }}>
            The report says so in its first line. A security problem does not belong in a public GitHub issue.{' '}
            {canSend
              ? <>Build the report and press Send to ContainAI: it arrives marked, and is read first.</>
              : <>Build the report, {onPhone ? 'share it as a file' : 'save it as a file'}, and send it privately.</>}
          </p>
        )}

        <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', marginBottom: '10px' }}>
          <button style={btn} onClick={build} disabled={busy}>{busy ? 'Building…' : '🧾 Build report'}</button>
          {report && <button style={btn} onClick={saveAsFile}>{onPhone ? '📄 Share as a file' : '📄 Save as a file'}</button>}
          {report && <button style={btn} onClick={copy}>{copied ? '✓ Copied' : '📋 Copy report'}</button>}
          {!security && <button style={btn} onClick={openIssues} title={ISSUES_URL}>Open GitHub issues</button>}
        </div>
        {canSend && report && !sent && (
          <div style={{ margin: '0 0 10px 0', padding: '10px', border: '1px solid #44475a', borderRadius: '8px' }}>
            <label htmlFor="report-contact" style={{ display: 'block', fontSize: '0.85rem', color: '#9aa5c4', marginBottom: '4px' }}>
              Your email address, if you want an answer. You can leave it empty.
            </label>
            <input
              id="report-contact"
              type="email"
              value={contact}
              onChange={(e) => setContact(e.target.value)}
              autoComplete="email"
              style={{ width: '100%', boxSizing: 'border-box', background: '#1e1f29', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '8px', fontSize: '0.9rem', marginBottom: '8px' }}
            />
            <button style={{ ...btn, background: 'rgba(80,250,123,0.18)', borderColor: '#50fa7b', color: '#50fa7b' }} onClick={send} disabled={sending}>
              {sending ? 'Sending…' : 'Send to ContainAI'}
            </button>
            <span style={{ marginLeft: '10px', color: '#9aa5c4', fontSize: '0.8rem' }}>It sends the report below, as you see it, and nothing else.</span>
          </div>
        )}
        {sent && <p role="status" style={{ color: '#50fa7b', fontSize: '0.85rem' }}>Sent to ContainAI. Thank you.{contact.trim() ? ' An answer will come to the address you gave.' : ''}</p>}
        {error && <p style={{ color: '#ff5555', fontSize: '0.85rem' }}>{error}</p>}
        {saved && (
          <p role="status" style={{ color: '#50fa7b', fontSize: '0.85rem', wordBreak: 'break-word' }}>
            {saved.note}{' '}
            {saved.folder && <button onClick={showFolder} style={{ background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', padding: 0, textDecoration: 'underline', fontSize: '0.85rem' }}>Show the folder</button>}
          </p>
        )}

        {report && (
          <>
            <p style={{ margin: '6px 0', color: '#9aa5c4', fontSize: '0.8rem' }}>
              Read it before you send it. Keys are masked automatically, but check for anything else you would rather not share.
            </p>
            <textarea
              readOnly
              value={shown}
              rows={14}
              style={{ width: '100%', boxSizing: 'border-box', background: '#1e1f29', color: '#ececec', border: '1px solid #44475a', borderRadius: '6px', padding: '8px', fontFamily: 'monospace', fontSize: '0.75rem' }}
            />
          </>
        )}
    </ControlsPage>
  );
}
