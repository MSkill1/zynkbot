import React, { useState, useEffect, useCallback, useRef } from "react";
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';

const inputStyle = { padding: '8px', borderRadius: '4px', border: '1px solid #44475a', background: '#282a36', color: '#f8f8f2', fontSize: '0.85rem', flex: 1, minWidth: 0, boxSizing: 'border-box' };
const button = { padding: '8px 14px', borderRadius: '4px', border: 'none', background: '#6272a4', color: '#fff', cursor: 'pointer', fontWeight: 'bold', fontSize: '0.82rem', whiteSpace: 'nowrap', minHeight: '38px' };
const quiet = { ...button, background: '#44475a', color: '#f8f8f2', fontWeight: 'normal' };
// A button that cannot be pressed yet looks it.
const off = (style, disabled) => (disabled ? { ...style, opacity: 0.5, cursor: 'not-allowed' } : style);
const text = { fontSize: '0.82rem', color: '#9aa5c4', lineHeight: 1.5 };
const strong = { color: '#f8f8f2' };

/** A day the service gives as seconds: "January 9, 2027". */
const day = (seconds) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' });

/**
 * Zynk Backup in the Storage panel: the backup ContainAI hosts, for people who would
 * rather pay a little than set up storage of their own (Matt's go, 2026-12-09). The backup
 * is locked on this device first, as always, so the service holds bytes it cannot read.
 *
 * It draws nothing until the app says the service exists (`zynk_backup_state` answers
 * `available`), so a build made before the service is live shows none of it. A device
 * signs in with a code sent by email; paying happens on the payment company's page, opened
 * in the browser, and never inside the app. A build for the Play Store shows no price and
 * no way to pay (`pay_here` false): there the panel only signs in, for someone who
 * already has Zynk Backup.
 *
 * `onChange({ offered, payHere, signedIn, on })` tells the panel around it what it found:
 * the service exists, this device is signed in, and (`on`) a backup can be stored there.
 * `stamp` is any value that changes when a backup or a restore has been tried, so what
 * the panel says about the account and its newest backup is asked for again (seen in the
 * trial of 2026-12-09: "Nothing is stored yet" stood under "Backed up 27 memories").
 * `askSignIn` is a number that goes up when the introduction's closing button is pressed
 * before the opening: the greyed box then shows its sign-in, as its own line does.
 */
export default function ZynkBackupPanel({ onChange, stamp, askSignIn = 0 }) {
  const [state, setState] = useState(null);
  const [email, setEmail] = useState('');
  const [code, setCode] = useState('');
  const [sent, setSent] = useState(false);
  const [busy, setBusy] = useState('');
  const [note, setNote] = useState(null); // { bad: boolean, text }
  // Before the service opens to everyone (state.open false) the box is greyed, with one
  // line. A beta tester opens the sign-in here (Matt, 2026-12-11; since 2026-12-21 the
  // service sends a code to any address that asks, so the line no longer speaks of an invitation).
  const [invited, setInvited] = useState(false);
  // "Delete my account" asks once before it does anything (Matt, 2026-12-28).
  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => { if (askSignIn) setInvited(true); }, [askSignIn]);
  const changed = useRef(onChange);
  changed.current = onChange;

  const load = useCallback(async () => {
    try {
      const s = await invoke('zynk_backup_state');
      setState(s || { available: false });
      if (s?.email) setEmail((typed) => typed || s.email);
      // Not yet open and not signed in: to the rest of the Storage panel it is not there.
      const offered = Boolean(s?.available) && (s?.open !== false || Boolean(s?.signed_in));
      const signedIn = offered && Boolean(s?.signed_in);
      // The payment has arrived: the line that asked for it has nothing left to say.
      if (s?.account?.can_upload) setNote((n) => (n?.pay ? null : n));
      // `soon`: the service exists and has not opened, so the box above is greyed.
      // `beforeOpening`: the paid service has not opened; a tester who is signed in is not shown a price.
      changed.current?.({ offered, soon: Boolean(s?.available) && !offered, beforeOpening: Boolean(s?.available) && s?.open === false, payHere: offered && Boolean(s?.pay_here), signedIn, on: signedIn && Boolean(s?.account?.can_upload) });
      return s;
    } catch (e) {
      console.debug('[Zynk Backup] state:', e);
      setState({ available: false });
      changed.current?.({ offered: false, payHere: false, signedIn: false, on: false });
      return null;
    }
  }, []);
  useEffect(() => {
    load();
    // Signing in on a paired device signs this one in: its pass arrives like the other keys.
    let unlisten;
    listen('api-keys-updated', () => { load(); }).then((fn) => { unlisten = fn; }).catch(() => {});
    return () => { if (typeof unlisten === 'function') unlisten(); };
  }, [load]);
  // A backup or a restore was tried: the account may read differently now.
  const first = useRef(true);
  useEffect(() => {
    if (first.current) { first.current = false; return; }
    load();
  }, [stamp, load]);

  // While the payment page is open in the browser, look again by itself: when the person
  // comes back to this window, and every few seconds for a few minutes. Seen on the first
  // real payment (2026-12-11): the account was paid and the line still asked for payment.
  const paying = Boolean(note?.pay);
  useEffect(() => {
    if (!paying) return undefined;
    let tries = 0;
    const look = () => { load(); };
    const timer = setInterval(() => { tries += 1; if (tries > 60) clearInterval(timer); else look(); }, 5000);
    window.addEventListener('focus', look);
    return () => { clearInterval(timer); window.removeEventListener('focus', look); };
  }, [paying, load]);

  if (!state?.available) return null;
  const closed = state.open === false && !state.signed_in;
  if (closed && !invited) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: '6px', border: '1px solid #44475a', borderRadius: '8px', padding: '10px', background: '#21222c' }}>
        <div style={{ opacity: 0.5 }}>
          <strong style={{ color: '#f8f8f2', fontSize: '0.9rem' }}><Icon name="cloud" /> Zynk Backup</strong>
          <div style={{ fontSize: '0.82rem', color: '#f8f8f2', lineHeight: 1.45, marginTop: '4px' }}>Not open yet.</div>
        </div>
        <div>
          <button onClick={() => setInvited(true)} style={{ background: 'none', border: 'none', padding: 0, color: '#6272a4', fontSize: '0.78rem', textDecoration: 'underline', cursor: 'pointer', fontFamily: 'inherit' }}>Beta testers: try Zynk Backup now</button>
        </div>
      </div>
    );
  }

  // One thing at a time; what the service or the app says back is shown as it is.
  const doing = async (what, work) => {
    setBusy(what); setNote(null);
    try { await work(); }
    catch (e) { setNote({ bad: true, text: String(e) }); }
    finally { setBusy(''); }
  };
  const sendCode = () => doing('code', async () => {
    await invoke('zynk_backup_send_code', { email: email.trim() });
    setSent(true);
    setNote({ bad: false, text: `If ${email.trim()} can receive mail, a code is on its way. It is good for ten minutes.` });
  });
  const signIn = () => doing('in', async () => {
    await invoke('zynk_backup_sign_in', { email: email.trim(), code });
    setCode(''); setSent(false);
    await load();
  });
  const pay = (plan) => doing(plan, async () => {
    await openUrl(await invoke('zynk_backup_pay_url', { plan }));
    setNote({ bad: false, pay: true, text: 'The payment page is open in your browser. When you have paid, come back here. If this page does not change by itself, press "Check again".' });
  });
  const manage = () => doing('manage', async () => { await openUrl(await invoke('zynk_backup_manage_url')); });
  const signOut = () => doing('out', async () => { await invoke('zynk_backup_sign_out'); await load(); });
  const again = () => doing('again', async () => { await load(); });
  const deleteAccount = () => doing('delete', async () => {
    await invoke('zynk_backup_delete_account');
    setConfirmDelete(false);
    await load();
    setNote({ bad: false, text: 'Your Zynk Backup account is deleted.' });
  });

  const a = state.account;
  const on = Boolean(state.signed_in && a?.can_upload);
  const plans = state.pay_here && (
    <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
      <button onClick={() => pay('monthly')} disabled={Boolean(busy)} style={off(button, Boolean(busy))}>{busy === 'monthly' ? 'Opening…' : '$3 a month'}</button>
      <button onClick={() => pay('yearly')} disabled={Boolean(busy)} style={off(button, Boolean(busy))}>{busy === 'yearly' ? 'Opening…' : '$30 a year'}</button>
      <button onClick={again} disabled={Boolean(busy)} style={quiet}>{busy === 'again' ? 'Checking…' : 'Check again'}</button>
    </div>
  );
  // What the account is, in a sentence or two.
  const account = a && (a.can_upload ? (
    <>
      <div style={text}>
        <b style={strong}>Backup and Restore on this device now use Zynk Backup.</b>{' '}
        {a.latest?.created_at ? `The newest backup stored is from ${day(a.latest.created_at)}.` : 'Nothing is stored yet: press Backup.'}{' '}
        {a.status === 'free' ? 'This account is free.'
          : a.status === 'past_due' ? 'The last payment did not go through; the card is being tried again.'
          : a.ends_at_period_end && a.paid_until ? `It is canceled and ends on ${day(a.paid_until)}.`
          : a.paid_until ? `Paid until ${day(a.paid_until)}; it renews by itself.` : ''}
      </div>
      {state.pay_here && a.status !== 'free' && (
        <div><button onClick={manage} disabled={Boolean(busy)} style={quiet}>{busy === 'manage' ? 'Opening…' : 'Change card or cancel'}</button></div>
      )}
    </>
  ) : (
    <>
      <div style={text}>
        {a.status === 'none'
          ? <><b style={strong}>This account has no subscription yet,</b> so nothing can be stored.</>
          : <><b style={strong}>The subscription has ended,</b> so nothing new can be stored.{a.can_download && a.restore_until ? ` Your last backup can still be restored until ${day(a.restore_until)}.` : ''}</>}
      </div>
      {plans || <div><button onClick={again} disabled={Boolean(busy)} style={quiet}>{busy === 'again' ? 'Checking…' : 'Check again'}</button></div>}
    </>
  ));

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '8px', border: '1px solid #44475a', borderRadius: '8px', padding: '10px', background: '#21222c' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' }}>
        <strong style={{ color: '#f8f8f2', fontSize: '0.9rem' }}><Icon name="cloud" /> Zynk Backup</strong>
        {state.signed_in && (
          <span style={{ fontSize: '0.75rem', padding: '2px 7px', borderRadius: '10px', background: on ? '#1a3a1a' : '#3a2a1a', color: on ? '#50fa7b' : '#ffb86c' }}>{on ? 'On' : 'Signed in'}</span>
        )}
      </div>
      {!state.signed_in ? (
        <>
          <div style={text}>
            {closed
              ? 'Testing the beta? Zynk Backup is free for you. Sign in with your email address: we send it a code. Your backup is locked on this device before it leaves, with a key only your devices have, so we cannot read it.'
              : state.pay_here
              ? 'We keep your backup for you, so there is no storage to set up. It is locked on this device before it leaves, with a key only your devices have, so we cannot read it. $3 a month or $30 a year. Sign in with your email address: we send it a code. New here? Sign in the same way, then choose a plan.'
              : 'Already have Zynk Backup? Sign in with your email address: we send it a code. Your backup is locked on this device before it leaves, with a key only your devices have, so we cannot read it.'}
          </div>
          <div style={{ display: 'flex', gap: '8px' }}>
            <input type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="Your email address" aria-label="Your email address" autoCapitalize="none" autoCorrect="off" style={inputStyle} />
            <button onClick={sendCode} disabled={Boolean(busy) || !email.trim()} style={off(button, Boolean(busy) || !email.trim())}>{busy === 'code' ? 'Sending…' : sent ? 'Send another' : 'Send me a code'}</button>
          </div>
          {sent && (
            <div style={{ display: 'flex', gap: '8px' }}>
              <input type="text" inputMode="numeric" value={code} onChange={(e) => setCode(e.target.value)} placeholder="The 8-digit code" aria-label="The code from the email" autoComplete="one-time-code" style={inputStyle} />
              <button onClick={signIn} disabled={Boolean(busy) || code.replace(/\D/g, '').length < 8} style={off(button, Boolean(busy) || code.replace(/\D/g, '').length < 8)}>{busy === 'in' ? 'Signing in…' : 'Sign in'}</button>
            </div>
          )}
        </>
      ) : (
        <>
          <div style={text}>Signed in as <b style={strong}>{state.email || 'your account'}</b>.</div>
          {account}
          <div style={{ display: 'flex', gap: '10px', alignItems: 'center' }}>
            <div style={{ ...text, flex: 1, fontSize: '0.78rem' }}>Your paired devices are signed in and out along with this one. After signing out, nothing more is stored with Zynk Backup from them. Backups already stored stay where they are.</div>
            <button onClick={signOut} disabled={Boolean(busy)} style={quiet}>{busy === 'out' ? 'Signing out…' : 'Sign out'}</button>
          </div>
          {!confirmDelete ? (
            <div>
              <button onClick={() => { setNote(null); setConfirmDelete(true); }} disabled={Boolean(busy)} style={{ background: 'none', border: 'none', padding: 0, color: '#6272a4', fontSize: '0.78rem', textDecoration: 'underline', cursor: 'pointer', fontFamily: 'inherit' }}>Delete my account</button>
            </div>
          ) : (
            <div role="group" aria-label="Delete my account" style={{ border: '1px solid #ff5555', borderRadius: '6px', padding: '8px', display: 'flex', flexDirection: 'column', gap: '8px' }}>
              <div style={{ ...text, color: '#f8f8f2' }}>
                Delete your Zynk Backup account? Every backup stored with us is removed, a subscription is stopped, and we forget your email address. Your paired devices are signed out too. This cannot be undone. The memories on this device stay as they are.
              </div>
              <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
                <button onClick={deleteAccount} disabled={Boolean(busy)} style={off({ ...button, background: '#ff5555' }, Boolean(busy))}>{busy === 'delete' ? 'Deleting…' : 'Yes, delete my account'}</button>
                <button onClick={() => setConfirmDelete(false)} disabled={Boolean(busy)} style={quiet}>Keep my account</button>
              </div>
            </div>
          )}
        </>
      )}
      {(note || state.note) && (
        <div role="status" style={{ fontSize: '0.8rem', color: (note ? note.bad : true) ? '#ff5555' : '#50fa7b' }}>{note ? note.text : state.note}</div>
      )}
    </div>
  );
}
