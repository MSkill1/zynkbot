import React, { useEffect, useRef, useState } from 'react';
import Icon, { KitIcon } from './Icon';
import { invoke } from '@tauri-apps/api/core';
import ControlsPage from './ControlsPage';

/**
 * The Kits page in System Controls (2026-11-27; design in labs/kits/KITS_DESIGN.md).
 * One row per kit with a switch. Switching a kit on asks its opening questions once, in
 * place; the answers can be changed later from the row. The kit's standing instructions
 * are shown in full so nothing is hidden. "Forget everything from this kit" deletes its
 * memories on every device. Kits that do not exist yet are listed greyed, labels only.
 *
 * Props: userId; onChanged() after any switch or forget, so the buttons above the message
 * box follow; notify(text) for errors; kind "snapin" lists the snap-ins (Diet) for the
 * Snap-ins page instead of the kits (Matt, 2026-12-06), with the same switches and links;
 * `family` ("personal" or "professional") keeps to one of that page's two headings;
 * `openAnswers`, a kit's id, opens that kit's questions as soon as the page has loaded and
 * brings its card into view: the way in from "Change your answers" in the Kits & snap-ins
 * list beside the message box (2026-12-19).
 *
 * A paid kit or snap-in is free for 7 days from its first switch-on (2026-12-06). The row
 * says where it stands: free in the beta, days left, or over.
 *
 * Until a paid kit is bought, its card while it is off has no switch: a tap opens a page
 * that describes it (what it does, the bonus, the price, the free days, where to buy it and
 * the box for the code), with the button that turns it on. Bought, or switched on in its
 * free days, the card is the kit itself (Matt, 2026-12-06: "the button will give the
 * description and a link to where you can buy it until it's purchased, at which point it
 * turns into the snap-in itself").
 */
/** Whether a page lists this kit: the Kits page the kits, the Snap-ins page the snap-ins of one family. */
const onPage = (k, snap, family) => (k.kind === 'snapin') === snap && (!family || (k.family || 'personal') === family);

/** "rice, pasta" -> ["rice", "pasta"]; a tick-list answer is kept as one line. */
const splitList = (v) => String(v || '').split(',').map((x) => x.trim()).filter(Boolean);

export default function KitsPanel({ userId, onChanged, notify, kind = 'kit', family = null, openAnswers = null }) {
  const snap = kind === 'snapin';
  const word = snap ? 'snap-in' : 'kit';
  const [view, setView] = useState(null);
  const [asking, setAsking] = useState(null);        // kit id whose questions are open
  const [answers, setAnswers] = useState({});
  const [showText, setShowText] = useState({});
  const [confirmForget, setConfirmForget] = useState(null);
  const [codes, setCodes] = useState({});              // purchase code being typed, per paid kit
  const [redeeming, setRedeeming] = useState(null);
  const [about, setAbout] = useState(null);            // kit id whose description page is open

  const load = async () => {
    try { setView(await invoke('list_kits')); } catch (e) { notify?.(`Could not load the kits: ${e}`); }
  };
  useEffect(() => { load(); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Sent here to change one kit's answers: its questions open once, when the list arrives.
  const root = useRef(null);
  const [opened, setOpened] = useState(false);
  const toShow = useRef(null);
  useEffect(() => {
    if (!openAnswers || opened || !view) return;
    const kit = view.kits.find((k) => k.id === openAnswers && onPage(k, snap, family));
    setOpened(true);
    if (!kit || !kit.enabled || (kit.questions || []).length === 0) return;
    setAnswers(kit.answers || {});
    setAsking(kit.id);
    toShow.current = kit.id;
  }, [openAnswers, opened, view, snap, family]);
  // Once the questions are drawn, the kit's card is brought to the top of the page: on a
  // phone it would otherwise open below the edge, under the page's own introduction. Once
  // only, so that typing an answer never moves the page.
  useEffect(() => {
    if (!toShow.current || asking !== toShow.current) return;
    const el = root.current && root.current.querySelector(`[data-kit="${toShow.current}"]`);
    toShow.current = null;
    if (el && el.scrollIntoView) el.scrollIntoView({ block: 'start' });
  }, [asking]);

  // The first time a kit goes on, a card says what you can say to it (Matt, 2026-11-29: "it's
  // not at all obvious that you could just say 'Hey Zynk, we're out of coffee'"); after that
  // the same card is behind "What you can say" under the kit.
  const [showIntro, setShowIntro] = useState(null);
  const save = async (kit, enabled, a) => {
    // The tick moves at once; the write and the reload follow (on the Pixel the tick lagged
    // the tap by seconds and looked broken, 2026-11-29).
    setView((v) => v && { ...v, kits: v.kits.map((k) => (k.id === kit.id ? { ...k, enabled, answers: a ?? k.answers } : k)) });
    // The card that says what you can say opens when a kit goes on, not each time its answers
    // are changed (2026-12-19: after Save it covered the kit, where the person looks to see
    // that the change was kept). A changed answer gets a line that says so instead.
    const wasOn = !!kit.enabled;
    if (enabled && !wasOn && (kit.intro || []).length) setShowIntro(kit.id);
    try {
      await invoke('set_kit_enabled', { kitId: kit.id, enabled, answers: a ?? null });
      await load();
      onChanged?.();
      if (enabled && wasOn && a) notify?.(`Saved your answers for the ${kit.name} ${word}.`);
    } catch (e) { notify?.(`Could not save: ${e}`); await load(); }
  };

  // A paid kit with no accepted code: the tick does nothing but open the code box.
  const [askCode, setAskCode] = useState(null);
  const redeem = async (kit) => {
    setRedeeming(kit.id);
    try {
      await invoke('redeem_kit_code', { kitId: kit.id, code: codes[kit.id] || '' });
      notify?.(`${kit.name} ${word} unlocked on all your devices.`);
      setAskCode(null); setAbout(null);
      await load();
    } catch (e) { notify?.(String(e), 7000); }
    setRedeeming(null);
  };

  const toggle = (kit) => {
    if (kit.enabled) { save(kit, false); return; }
    if (kit.unlocked === false) { setAskCode(kit.id); return; }
    if (kit.questions.length === 0) { save(kit, true, {}); return; }
    // The questions are already open: the tick is the natural "Turn on", with whatever has
    // been typed so far (Matt, 2026-11-30, Pixel: a second tap on the box wiped his answers
    // and then seemed to do nothing, because it only reopened the questions).
    if (asking === kit.id) { setAsking(null); save(kit, true, answers); return; }
    setAnswers(kit.answers || {});
    setAsking(kit.id);
  };

  const forget = async (kit) => {
    try {
      const n = await invoke('forget_kit', { kitId: kit.id, userId });
      setConfirmForget(null);
      notify?.(n === 0 ? 'Nothing to forget yet.' : `Forgot ${n} ${n === 1 ? 'memory' : 'memories'} from the ${kit.name} ${word}.`);
      await load();
      onChanged?.();
    } catch (e) { notify?.(`Could not forget: ${e}`); }
  };

  if (!view) return <div style={{ color: '#9aa5c4', fontSize: '0.85rem' }}>Loading…</div>;

  const row = { background: '#1e1f29', border: '1px solid #44475a', borderRadius: '10px', padding: '10px 12px', marginBottom: '8px' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem', lineHeight: 1.45 };
  const linkBtn = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.8rem', padding: 0 };
  const btn = { background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '7px 12px', cursor: 'pointer', fontSize: '0.85rem' };

  return (
    <div ref={root}>
      {view.kits.filter((k) => onPage(k, snap, family)).map((kit) => {
        const access = kit.access || (kit.paid ? 'beta' : 'free');
        const days = kit.trial_days_left || 0;
        // Paid, not bought, and off: the card describes it; the switch is on that page.
        const locked = !!kit.paid && access !== 'owned' && access !== 'free' && !kit.enabled;
        return (
        // A snap-in is drawn as the same rounded card as the planned ones under it (Matt,
        // 2026-12-06), in green because it exists; a kit keeps its plain row.
        <div key={kit.id} data-kit={kit.id} className={snap ? 'controls-menu-btn controls-menu-row' : undefined}
          style={snap ? { borderColor: '#50fa7b', flexDirection: 'column', alignItems: 'stretch', display: 'flex' } : row}>
          {locked ? (
            <button type="button" onClick={() => setAbout(kit.id)} aria-label={`${kit.name}: what it does and what it costs`}
              style={{ display: 'flex', alignItems: 'center', gap: '12px', width: '100%', background: 'none', border: 'none', padding: 0, margin: 0, color: 'inherit', font: 'inherit', textAlign: 'left', cursor: 'pointer' }}>
              {snap && <span className="controls-menu-icon"><KitIcon kit={kit} size={20} /></span>}
              <span style={{ flex: 1, minWidth: 0, paddingLeft: snap ? 0 : '26px' }}>
                {snap ? <b style={{ display: 'block', fontSize: '1rem' }}>{kit.name}</b> : <strong><KitIcon kit={kit} /> {kit.name}</strong>}
                <div style={small}>{kit.tagline}</div>
                <div style={{ color: '#8be9fd', fontSize: '0.8rem', marginTop: '3px' }}>What it does and what it costs ›</div>
              </span>
            </button>
          ) : (
          <label style={{ display: 'flex', alignItems: snap ? 'center' : 'flex-start', gap: snap ? '12px' : '10px', cursor: 'pointer' }}>
            {snap && <span className="controls-menu-icon"><KitIcon kit={kit} size={20} /></span>}
            {!snap && <input type="checkbox" checked={kit.enabled} onChange={() => toggle(kit)} style={{ width: 'auto', margin: '4px 0 0' }} />}
            <span style={{ flex: 1, minWidth: 0 }}>
              {snap ? <b style={{ display: 'block', fontSize: '1rem' }}>{kit.name}</b> : <strong><KitIcon kit={kit} /> {kit.name}</strong>}
              <div style={small}>{kit.tagline}</div>
            </span>
            {snap && <input type="checkbox" checked={kit.enabled} onChange={() => toggle(kit)} aria-label={`${kit.name} on`} style={{ width: '20px', height: '20px', margin: 0, flexShrink: 0 }} />}
          </label>
          )}

          {access === 'beta' && !kit.enabled && (
            <div style={{ ...small, paddingLeft: '26px', marginTop: '2px' }}>A paid {word}, free while Zynkbot is in beta. After the beta it is free for the first 7 days.</div>
          )}
          {access === 'trial' && !kit.enabled && (
            <div style={{ ...small, paddingLeft: '26px', marginTop: '2px' }}>A paid {word}. Free for {days} {days === 1 ? 'day' : 'days'} from when you switch it on: no card, no account.</div>
          )}
          {access === 'trial' && kit.enabled && askCode !== kit.id && (
            <div style={{ ...small, paddingLeft: '26px', marginTop: '2px' }}>
              Free trial: {days} {days === 1 ? 'day' : 'days'} left. <button type="button" style={linkBtn} onClick={() => setAskCode(kit.id)}>Enter a purchase code</button>
            </div>
          )}
          {access === 'ended' && askCode !== kit.id && (
            <div style={{ ...small, paddingLeft: '26px', marginTop: '2px', color: '#ffb86c' }}>Your 7 free days are over. What it kept is still here.</div>
          )}
          {askCode === kit.id && (
            <div style={{ marginTop: '10px', paddingLeft: '26px' }}>
              <div style={{ ...small, marginBottom: '6px' }}>
                The {kit.name} {word} is {snap ? 'paid for separately, and that' : 'a one-time purchase that'} keeps Zynkbot free for everyone. Buy it at{' '}
                <button type="button" style={linkBtn} onClick={() => window.open('https://containai.ai/zynkbot/kits/', '_blank')}>containai.ai/zynkbot/kits</button>
                {' '}and enter the code from the thanks page here. It is checked with containai.ai once; nothing else is sent.
              </div>
              <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                <input type="text" value={codes[kit.id] || ''} placeholder={`${kit.id.toUpperCase()}-XXXX-XXXX-XXXX`} autoCapitalize="characters" autoCorrect="off" spellCheck={false}
                  onChange={(e) => setCodes({ ...codes, [kit.id]: e.target.value })}
                  style={{ flex: 1, minWidth: 0, boxSizing: 'border-box', background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '6px 8px', fontSize: '0.85rem', fontFamily: 'monospace' }} />
                <button type="button" disabled={redeeming === kit.id} style={{ ...btn, background: '#50fa7b', color: '#282a36' }} onClick={() => redeem(kit)}>{redeeming === kit.id ? 'Checking…' : 'Unlock'}</button>
                <button type="button" style={btn} onClick={() => setAskCode(null)}>Cancel</button>
              </div>
            </div>
          )}

          {asking === kit.id && (
            <div style={{ marginTop: '10px', paddingLeft: '26px' }}>
              <div style={{ ...small, marginBottom: '6px' }}>{kit.enabled
                ? `What you told this ${word}. Zynkbot keeps the answers in mind while it is on. Change any of them, or empty a box, and press Save.`
                : `A couple of questions first. Zynkbot keeps the answers in mind while the ${word} is on. Leave one blank if you like.`}</div>
              {kit.questions.map((q) => (
                <div key={q.id} style={{ marginBottom: '8px' }}>
                  <div style={{ fontSize: '0.85rem', marginBottom: '3px' }}>{q.text}</div>
                  {(q.options || []).length > 0 ? (
                    // A tick list (the Kitchen kit's cupboard, fridge and spices, 2026-12-03): the
                    // answer is the ticked entries, kept as one comma-separated line.
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px 10px' }}>
                      {/* The user's own items (added in the Kitchen window, 2026-12-04) show after the usual ones and are kept when a usual one is ticked. */}
                      {[...q.options, ...splitList(answers[q.id]).filter((x) => !q.options.includes(x))].map((opt) => {
                        const cur = splitList(answers[q.id]);
                        const ticked = cur.includes(opt);
                        return (
                          <label key={opt} style={{ display: 'flex', alignItems: 'center', gap: '4px', fontSize: '0.8rem', cursor: 'pointer', width: 'calc(50% - 5px)' }}>
                            <input type="checkbox" checked={ticked} style={{ width: 'auto', margin: 0 }}
                              onChange={() => {
                                const kept = ticked ? cur.filter((x) => x !== opt) : [...cur, opt];
                                const next = [...q.options.filter((o) => kept.includes(o)), ...kept.filter((x) => !q.options.includes(x))];
                                setAnswers({ ...answers, [q.id]: next.join(', ') });
                              }} />
                            {opt}
                          </label>
                        );
                      })}
                    </div>
                  ) : (
                    <input type="text" value={answers[q.id] || ''} onChange={(e) => setAnswers({ ...answers, [q.id]: e.target.value })}
                      style={{ width: '100%', boxSizing: 'border-box', background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '6px 8px', fontSize: '0.85rem' }} />
                  )}
                </div>
              ))}
              {/* The buttons stay at the foot of the page while the questions scroll (2026-12-19):
                  the Kitchen kit's four check lists put Save two screens below its first
                  question on a phone, and an answer changed and not saved is lost with the page. */}
              <div style={{ display: 'flex', gap: '8px', position: 'sticky', bottom: 0, zIndex: 1, background: snap ? '#2d2f3f' : '#1e1f29', padding: '8px 0 10px', borderTop: '1px solid #44475a' }}>
                <button type="button" style={{ ...btn, background: '#50fa7b', color: '#282a36' }} onClick={() => { setAsking(null); save(kit, true, answers); }}>
                  {kit.enabled ? 'Save' : 'Turn on'}
                </button>
                <button type="button" style={btn} onClick={() => setAsking(null)}>Cancel</button>
              </div>
            </div>
          )}

          {showIntro === kit.id && (
            <div style={{ marginTop: '10px', marginLeft: '26px', padding: '10px 12px', borderRadius: '8px', background: '#282a36', borderLeft: '3px solid #50fa7b' }}>
              <div style={{ fontSize: '0.9rem', marginBottom: '6px' }}><strong><KitIcon kit={kit} /> {kit.name} is on.</strong> {kit.id === 'scanner' ? 'How to use it:' : 'What you can say:'}</div>
              {(kit.intro || []).map((t, i) => <div key={i} style={{ ...small, color: '#f8f8f2', marginBottom: '5px' }}>{t}</div>)}
              <button type="button" style={{ ...btn, marginTop: '4px', background: '#50fa7b', color: '#282a36' }} onClick={() => setShowIntro(null)}>Got it</button>
            </div>
          )}

          {/* The links under a kit. "Forget everything" shows while the kit is off too (2026-11-28):
              the page says to turn a kit off and then forget, and the link used to go with the switch. */}
          {asking !== kit.id && (
            <div style={{ marginTop: '8px', paddingLeft: '26px', display: 'flex', gap: '14px', flexWrap: 'wrap' }}>
              {kit.enabled && kit.questions.length > 0 && <button type="button" style={linkBtn} onClick={() => { setAnswers(kit.answers || {}); setAsking(kit.id); }}>Your answers</button>}
              {kit.enabled && (kit.intro || []).length > 0 && showIntro !== kit.id && <button type="button" style={linkBtn} onClick={() => setShowIntro(kit.id)}>{kit.id === 'scanner' ? 'How to use it' : 'What you can say'}</button>}
              {kit.enabled && kit.paid && access !== 'owned' && <button type="button" style={linkBtn} onClick={() => setAbout(kit.id)}>About and price</button>}
              {!locked && (kit.how || []).length > 0 && <button type="button" style={linkBtn} onClick={() => setShowText({ ...showText, [kit.id]: !showText[kit.id] })}>
                {showText[kit.id] ? 'Hide how it works' : 'How it works'}
              </button>}
              {confirmForget === kit.id
                ? <span style={{ fontSize: '0.8rem' }}>Delete every {kit.name} memory on every device? <button type="button" style={{ ...linkBtn, color: '#ff5555' }} onClick={() => forget(kit)}>Yes, forget it all</button> · <button type="button" style={linkBtn} onClick={() => setConfirmForget(null)}>No</button></span>
                : <button type="button" style={{ ...linkBtn, color: '#ffb86c' }} onClick={() => setConfirmForget(kit.id)}>Forget everything from this {word}</button>}
            </div>
          )}

          {showText[kit.id] && (
            <div style={{ marginTop: '8px', paddingLeft: '26px' }}>
              {(kit.how || []).map((t, i) => <div key={i} style={{ ...small, color: '#f8f8f2', marginBottom: '5px' }}>{t}</div>)}
            </div>
          )}
        </div>
        );
      })}

      {(() => {
        const kit = view.kits.find((k) => k.id === about);
        if (!kit) return null;
        const access = kit.access || 'beta';
        const days = kit.trial_days_left || 0;
        const kindOf = (k) => (k.kind === 'snapin' ? 'snap-in' : 'kit');
        const w = kindOf(kit);
        const from = view.kits.filter((k) => (k.includes || []).includes(kit.id));      // what brings this one with it
        const head = { fontSize: '0.8rem', color: '#9aa5c4', textTransform: 'uppercase', letterSpacing: '0.04em', margin: '16px 0 6px' };
        const para = { fontSize: '0.9rem', lineHeight: 1.5, marginBottom: '7px' };
        const start = () => { setAbout(null); toggle(kit); };
        return (
          <ControlsPage icon={kit.lucide || kit.id} title={kit.name} subtitle={kit.tagline} accent="#50fa7b" zIndex={1100} closeLabel={`Back to the ${snap ? 'snap-ins' : 'kits'}`} onClose={() => setAbout(null)}>
            {(kit.intro || []).length > 0 && <div style={{ ...head, marginTop: 0 }}>What you do with it</div>}
            {(kit.intro || []).map((t, i) => <div key={`i${i}`} style={para}>{t}</div>)}

            {(kit.bonus || from.length > 0) && (
              <div style={{ margin: '16px 0 4px', padding: '10px 12px', borderRadius: '8px', background: '#282a36', borderLeft: '3px solid #f1fa8c' }}>
                <div style={{ fontSize: '0.9rem', marginBottom: '4px' }}><strong><Icon name="gift" /> Bonus</strong></div>
                {kit.bonus && <div style={{ ...para, marginBottom: 0 }}>{kit.bonus}</div>}
                {from.map((k) => <div key={k.id} style={{ ...para, marginBottom: 0 }}>This {w} comes free with the {k.name} {kindOf(k)}: buy {k.name} and it is yours for good.</div>)}
              </div>
            )}

            <div style={head}>What it costs</div>
            <div style={para}><strong>{kit.price}</strong></div>
            {access === 'beta' && <div style={para}>Free while Zynkbot is in beta, and there is nothing to buy yet. After the beta the first 7 days are free: no card, no account.</div>}
            {access === 'trial' && !kit.enabled && <div style={para}>Free for {days} {days === 1 ? 'day' : 'days'} from when you switch it on: no card, no account. What it keeps stays yours either way.</div>}
            {access === 'trial' && kit.enabled && <div style={para}>Free trial: {days} {days === 1 ? 'day' : 'days'} left.</div>}
            {access === 'ended' && <div style={{ ...para, color: '#ffb86c' }}>Your 7 free days are over. What it kept is still here.</div>}

            {kit.paid && (
              <>
                <div style={head}>Why it is paid</div>
                <div style={para}>
                  Zynkbot is free, and one person builds it. A few optional {snap ? 'snap-ins and kits' : 'kits and snap-ins'} like this one are paid,
                  and that money is what pays for the work. Nothing you need is among them: memory, sync, voice and everything else in Zynkbot stay free.
                </div>
              </>
            )}

            {!kit.enabled && access !== 'ended' && (
              <button type="button" style={{ ...btn, background: '#50fa7b', color: '#282a36', padding: '10px 16px', fontSize: '0.95rem', fontWeight: 600 }} onClick={start}>
                {access === 'trial' ? `Try it free for ${days} ${days === 1 ? 'day' : 'days'}` : 'Turn it on'}
              </button>
            )}

            {access !== 'beta' && (
              <>
                <div style={head}>Buying it</div>
                <div style={para}>
                  Buy it at{' '}
                  <button type="button" style={{ ...linkBtn, fontSize: '0.9rem' }} onClick={() => window.open('https://containai.ai/zynkbot/kits/', '_blank')}>containai.ai/zynkbot/kits</button>
                  {' '}and enter the code from the thanks page here. The code is checked with containai.ai once; nothing else is sent. It unlocks the {w} on all your devices.
                </div>
                <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                  <input type="text" value={codes[kit.id] || ''} placeholder={`${kit.id.toUpperCase()}-XXXX-XXXX-XXXX`} aria-label="Purchase code" autoCapitalize="characters" autoCorrect="off" spellCheck={false}
                    onChange={(e) => setCodes({ ...codes, [kit.id]: e.target.value })}
                    style={{ flex: 1, minWidth: 0, boxSizing: 'border-box', background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '8px', fontSize: '0.85rem', fontFamily: 'monospace' }} />
                  <button type="button" disabled={redeeming === kit.id} style={{ ...btn, background: '#50fa7b', color: '#282a36' }} onClick={() => redeem(kit)}>{redeeming === kit.id ? 'Checking…' : 'Unlock'}</button>
                </div>
              </>
            )}

            {(kit.how || []).length > 0 && <div style={head}>How it works, and where your data is</div>}
            {(kit.how || []).map((t, i) => <div key={`h${i}`} style={para}>{t}</div>)}
          </ControlsPage>
        );
      })()}

      {!snap && <div style={{ ...small, margin: '14px 0 6px' }}>Later</div>}
      {!snap && view.future.map(([name, icon]) => (
        <div key={name} style={{ ...row, opacity: 0.45, padding: '8px 12px' }}>
          <span>{icon} {name}</span>
        </div>
      ))}
    </div>
  );
}
