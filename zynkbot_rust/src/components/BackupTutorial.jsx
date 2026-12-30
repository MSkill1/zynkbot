import React, { useState, useEffect, useMemo } from "react";
import Icon from './Icon';
import { forThisCopy, useSellsHere } from '../utils/playCopy';

/**
 * The cloud backup's introduction (Matt, 2026-12-08: "some kind of video where we just
 * don't even have anything except words flashing across a screen ... this is your cloud
 * backup, it can be a little difficult to set up, I'm going to walk you through it").
 * Not a video file: a run of screens of words that turn by themselves, so it weighs
 * nothing, can be paused and stepped, and is corrected by editing a line here.
 */
export const INTRO_SCREENS = [
  "This is your cloud backup.",
  "Zynkbot keeps your memories on your own devices. Nobody else holds a copy.",
  "So if your devices are lost or broken, your memories are gone with them.",
  "A backup is a second copy, kept somewhere safe, away from your devices.",
  "It is locked before it leaves this device, with a key only your devices hold.",
  "The company that stores it cannot read it. Neither can we.",
  "The storage is a free Cloudflare account that belongs to you, not to us.",
  "It takes about ten minutes to set up, and you do it once.",
  "I will walk you through it, one step at a time.",
  "After that, one tap on Backup saves everything. One tap on Restore brings it back, on this device or a new one.",
];

// Where Zynk Backup can be bought (ZynkBackupPanel: the service exists and this is not a
// Play Store build), the introduction is about Zynk Backup and nothing else. Until
// 2026-12-09 it said there were two ways and named storage of one's own as the free one
// (Matt, on the wording that sells the subscription: "I don't want any reference to any
// kind of free way to do this"). The first five screens are the same as above, so nothing
// jumps if the answer about the service arrives a moment late.
export const INTRO_SCREENS_HOSTED = [
  ...INTRO_SCREENS.slice(0, 5),
  "Whoever stores it cannot read it. That includes us.",
  "With Zynk Backup we store it for you, for $3 a month or $30 a year. Nothing to set up.",
  "One tap on Backup saves everything. One tap on Restore brings it back, on this device or a new one.",
];

// Before Zynk Backup opens to everyone, a beta tester can use it free, with nothing to set
// up, so there too the introduction is about Zynk Backup (Matt, 2026-12-21: "we need the
// introduction about Zynk Backup"). Until then a new tester's first sight of Storage was
// the introduction above, which leads to the ten-minute setup at Cloudflare and never
// names Zynk Backup. These are the screens of where it is sold, with the price screen
// replaced; the closing button opens the sign-in (`onUse`).
export const INTRO_SCREENS_BETA = [
  ...INTRO_SCREENS.slice(0, 5),
  "Whoever stores it cannot read it. That includes us.",
  "During the beta, Zynk Backup stores it for you, free. Nothing to set up.",
  "One tap on Backup saves everything. One tap on Restore brings it back, on this device or a new one.",
];

// Long enough to read each screen twice at an easy pace.
export const screenMs = (text) => Math.max(3500, 1500 + text.split(/\s+/).length * 380);

const overlay = { position: 'fixed', inset: 0, zIndex: 4000, background: '#1e1f2e', display: 'flex', flexDirection: 'column', color: '#f8f8f2' };
const round = { background: 'none', border: '1px solid #44475a', color: '#f8f8f2', width: '44px', height: '44px', borderRadius: '50%', fontSize: '1.1rem', cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0 };
const solid = { background: '#50fa7b', border: 'none', color: '#282a36', fontWeight: 'bold', fontSize: '0.95rem', padding: '12px 20px', borderRadius: '8px', cursor: 'pointer', minHeight: '44px' };
const plain = { background: 'none', border: '1px solid #44475a', color: '#f8f8f2', fontSize: '0.95rem', padding: '12px 20px', borderRadius: '8px', cursor: 'pointer', minHeight: '44px' };

export function BackupIntro({ onClose, onSteps, onUse, hosted = false, beta = false }) {
  // One past the last screen is the closing card with its buttons.
  const [at, setAt] = useState(0);
  const [playing, setPlaying] = useState(true);
  const sellsHere = useSellsHere();
  const screens = useMemo(() => (beta ? INTRO_SCREENS_BETA : hosted ? INTRO_SCREENS_HOSTED : INTRO_SCREENS).map((t) => forThisCopy(t, sellsHere)), [beta, hosted, sellsHere]);
  const end = at >= screens.length;

  useEffect(() => {
    if (!playing || end) return undefined;
    const t = setTimeout(() => setAt((n) => n + 1), screenMs(screens[at]));
    return () => clearTimeout(t);
  }, [at, playing, end, screens]);

  return (
    <div style={overlay} role="dialog" aria-label="About the cloud backup">
      <style>{'@keyframes zynk-intro-in { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }'}</style>
      <div style={{ display: 'flex', justifyContent: 'flex-end', padding: '16px' }}>
        <button style={round} onClick={onClose} title="Close" aria-label="Close the introduction"><Icon name="close" /></button>
      </div>
      <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', padding: '0 28px', textAlign: 'center' }}>
        {end ? (
          <div key="end" style={{ animation: 'zynk-intro-in 0.5s ease', display: 'flex', flexDirection: 'column', gap: '14px', alignItems: 'center', maxWidth: '420px' }}>
            <div style={{ fontSize: '1.5rem', lineHeight: 1.4, marginBottom: '8px' }}>Ready when you are.</div>
            {(hosted || beta)
              ? <button style={{ ...solid, width: '100%' }} onClick={beta && onUse ? onUse : onClose}>Use Zynk Backup</button>
              : <button style={{ ...solid, width: '100%' }} onClick={onSteps}>Show me the steps</button>}
            <button style={{ ...plain, width: '100%' }} onClick={() => { setAt(0); setPlaying(true); }}><Icon name="again" /> Play it again</button>
            <button style={{ ...plain, width: '100%', border: 'none', color: '#9aa5c4' }} onClick={onClose}>Not now</button>
          </div>
        ) : (
          <div key={at} data-testid="intro-words" aria-live="polite" style={{ animation: 'zynk-intro-in 0.6s ease', fontSize: 'clamp(1.35rem, 5vw, 2rem)', lineHeight: 1.45, maxWidth: '640px' }}>
            {screens[at]}
          </div>
        )}
      </div>
      {!end && (
        <div style={{ padding: '16px 20px 28px', display: 'flex', flexDirection: 'column', gap: '16px', alignItems: 'center' }}>
          <div style={{ display: 'flex', gap: '6px' }} aria-hidden="true">
            {screens.map((_, i) => (
              <span key={i} style={{ width: i === at ? '18px' : '6px', height: '6px', borderRadius: '3px', background: i <= at ? '#8be9fd' : '#44475a', transition: 'width 0.3s' }} />
            ))}
          </div>
          <div style={{ display: 'flex', gap: '18px', alignItems: 'center' }}>
            <button style={{ ...round, opacity: at === 0 ? 0.35 : 1 }} disabled={at === 0} onClick={() => setAt((n) => Math.max(0, n - 1))} title="Back" aria-label="Back one screen">
              <span style={{ display: 'inline-flex', transform: 'rotate(180deg)' }}><Icon name="chevron" /></span>
            </button>
            <button style={{ ...round, width: '56px', height: '56px', borderColor: '#8be9fd' }} onClick={() => setPlaying((p) => !p)} title={playing ? 'Pause' : 'Play'} aria-label={playing ? 'Pause' : 'Play'}>
              <Icon name={playing ? 'pause' : 'play'} />
            </button>
            <button style={round} onClick={() => setAt((n) => n + 1)} title="Next" aria-label="Next screen"><Icon name="chevron" /></button>
          </div>
        </div>
      )}
    </div>
  );
}

const STEP_KEY = 'zynk_backup_step';
const link = { background: '#44475a', border: 'none', color: '#f8f8f2', fontSize: '0.9rem', padding: '10px 14px', borderRadius: '6px', cursor: 'pointer', minHeight: '42px', display: 'inline-flex', alignItems: 'center', gap: '8px' };
const b = { color: '#f8f8f2' };
const para = { margin: '0 0 12px', lineHeight: 1.55 };

/**
 * The written steps, one to a page, for going back and forth between Zynkbot and the
 * Cloudflare page on one phone: each step opens the page it is about, the bucket name is
 * copied with a tap, and the step you were on is kept (the phone may close the app while
 * the browser is in front). `fields` is the settings panel's own boxes and Save, so what
 * is typed on the fifth step is what the panel holds. `hosted` is true where Zynk Backup is
 * offered: the steps then say nothing of what Cloudflare charges or does not (Matt,
 * 2026-12-09: no reference to a free way where the service is offered).
 */
export function BackupSteps({ bucketName, onOpen, fields, saved, onShowKey, onClose, hosted = false }) {
  const [at, setAtState] = useState(() => {
    const n = parseInt((typeof localStorage !== 'undefined' && localStorage.getItem(STEP_KEY)) || '0', 10);
    return Number.isFinite(n) && n >= 0 && n < 6 ? n : 0;
  });
  const [copied, setCopied] = useState(false);
  const setAt = (n) => { setAtState(n); try { localStorage.setItem(STEP_KEY, String(n)); } catch (_) { /* private mode */ } };
  const done = () => { try { localStorage.removeItem(STEP_KEY); } catch (_) { /* private mode */ } onClose(); };
  const copyName = async () => { try { await navigator.clipboard.writeText(bucketName); setCopied(true); setTimeout(() => setCopied(false), 2000); } catch (_) { /* no clipboard */ } };

  const steps = [
    { title: 'Make a Cloudflare account', body: (
      <>
        <p style={para}>Cloudflare is the company that will hold your locked backup. {hosted ? 'The account is yours, not ours.' : 'The account is free, and it is yours, not ours.'}</p>
        <p style={para}><button style={link} onClick={() => onOpen('https://dash.cloudflare.com/sign-up')}>Open Cloudflare sign-up</button></p>
        <p style={para}>Cloudflare sends an email to confirm your address. Confirm it, then come back here.</p>
        <p style={{ ...para, color: '#9aa5c4' }}>Already have an account? Go on to the next step.</p>
      </>
    ) },
    { title: 'Turn on R2', body: (
      <>
        <p style={para}><b style={b}>R2</b> is Cloudflare's name for file storage. In the Cloudflare menu it is under <b style={b}>Storage &amp; databases</b>.</p>
        <p style={para}><button style={link} onClick={() => onOpen('https://dash.cloudflare.com/?to=/:account/r2/overview')}>Open R2 in Cloudflare</button></p>
        <p style={para}>The first time, Cloudflare takes you through a short checkout, and may ask for a payment method.{hosted ? '' : ' The first 10 GB each month are free, and a backup of your memories is far smaller than that.'}</p>
      </>
    ) },
    { title: 'Make a bucket', body: (
      <>
        <p style={para}>A bucket is the folder your backup goes into. On the R2 page, press <b style={b}>Create bucket</b>.</p>
        <p style={para}>Give it exactly this name:</p>
        <p style={{ ...para, display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap' }}>
          <code style={{ background: '#1e1f2e', border: '1px solid #44475a', borderRadius: '6px', padding: '9px 12px', color: '#50fa7b', fontSize: '0.95rem', overflowWrap: 'anywhere' }}>{bucketName}</code>
          <button style={link} onClick={copyName}><Icon name={copied ? 'check' : 'copy'} /> {copied ? 'Copied' : 'Copy the name'}</button>
        </p>
        <p style={para}>Leave the location on <b style={b}>Automatic</b> and the storage class on <b style={b}>Standard</b>, then press <b style={b}>Create bucket</b>.</p>
        <p style={{ ...para, color: '#9aa5c4' }}>One bucket holds one person's backup. Someone else in the house needs a bucket of their own, with another name.</p>
      </>
    ) },
    { title: 'Make a key for Zynkbot', body: (
      <>
        <p style={para}>Zynkbot needs a key to put the backup in your bucket. Cloudflare calls it an <b style={b}>API token</b>.</p>
        <p style={para}><button style={link} onClick={() => onOpen('https://dash.cloudflare.com/?to=/:account/r2/api-tokens')}>Open R2 API tokens</button></p>
        <p style={para}>Press <b style={b}>Create Account API token</b> (Create User API token works too). Under Permissions choose <b style={b}>Object Read &amp; Write</b>. Leave the rest as it is, and press the Create button at the bottom.</p>
        <p style={{ ...para, color: '#ffb86c' }}>The permission matters: a key that can only read cannot back up.</p>
      </>
    ) },
    { title: 'Copy three values into Zynkbot', body: (
      <>
        <p style={para}>Cloudflare now shows the key's values, and shows the secret <b style={b}>only this once</b>. If you close that page too soon, or copy a value wrong, you have to start over and make a new key. Copy each one and paste it here:</p>
        {fields}
        <p style={{ ...para, margin: '12px 0', color: '#9aa5c4' }}>The endpoint is the address that ends in <b style={b}>r2.cloudflarestorage.com</b>. Save tries the key with Cloudflare and tells you if something is off. To make a new key, go back a step.</p>
      </>
    ) },
    { title: 'Back up, and keep the key safe', body: (
      <>
        <p style={para}>{saved ? 'The storage is set up.' : 'Once Save has worked, the storage is set up.'} Close this, and press <b style={b}>Backup</b> in the Memory Manager to make the first backup.</p>
        <p style={para}>One more thing. Every backup is locked with an encryption key that lives on your devices. If you ever lose all of them, that key is the only way to open the backup.</p>
        <p style={para}>The easy way to keep it is a <b style={b}>passphrase</b>: a sentence of your own that Zynkbot turns into the key. Press <b style={b}>Show the key</b>, then <b style={b}>Use passphrase instead</b>, and type it twice. If you would rather not make one up, <b style={b}>Suggest one</b> in that window offers five everyday words to write down. On a new device you type the same sentence in the same place, and Restore opens your backup. If you would sooner store the long key itself, <b style={b}>I have a saved key</b> in that window takes it back on a new device.</p>
        {onShowKey && <p style={para}><button style={{ ...link, background: '#ffb86c', color: '#282a36', fontWeight: 'bold' }} onClick={onShowKey}><Icon name="key" /> Show the key</button></p>}
        <p style={para}>Set the passphrase before your first backup. If you set or change it later, press Backup again: an earlier backup stays locked with the earlier key.</p>
        <p style={{ ...para, color: '#9aa5c4' }}>You can open these steps again any time, from Storage in the Memory Manager.</p>
      </>
    ) },
  ];
  const last = at === steps.length - 1;

  return (
    <div style={{ ...overlay, background: 'rgba(0,0,0,0.6)', alignItems: 'center', justifyContent: 'center', padding: '12px' }} role="dialog" aria-label="Backup setup steps">
      <div style={{ background: '#282a36', border: '1px solid #44475a', borderRadius: '10px', width: '100%', maxWidth: '520px', maxHeight: '100%', display: 'flex', flexDirection: 'column', boxSizing: 'border-box' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '10px', padding: '14px 16px', borderBottom: '1px solid #44475a' }}>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontSize: '0.78rem', color: '#8be9fd' }}>Step {at + 1} of {steps.length}</div>
            <div style={{ fontSize: '1.05rem', fontWeight: 'bold' }}>{steps[at].title}</div>
          </div>
          <button style={{ ...round, width: '38px', height: '38px' }} onClick={onClose} title="Close" aria-label="Close the steps"><Icon name="close" /></button>
        </div>
        <div style={{ padding: '16px', overflowY: 'auto', fontSize: '0.95rem', color: '#d7dbe8', minHeight: '290px', boxSizing: 'border-box' }}>{steps[at].body}</div>
        <div style={{ display: 'flex', gap: '10px', padding: '12px 16px', borderTop: '1px solid #44475a' }}>
          <button style={{ ...plain, flex: 1, opacity: at === 0 ? 0.4 : 1 }} disabled={at === 0} onClick={() => setAt(at - 1)}>Back</button>
          {last
            ? <button style={{ ...solid, flex: 1 }} onClick={done}>Done</button>
            : <button style={{ ...solid, flex: 1 }} onClick={() => setAt(at + 1)}>Next</button>}
        </div>
      </div>
    </div>
  );
}
