import React, { useEffect, useState, useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import ControlsPage from './ControlsPage';

const splitList = (v) => String(v || '').split(',').map((x) => x.trim()).filter(Boolean);
/** How long a bought grocery item counts as in the kitchen; the same number as kits.rs. */
const PANTRY_DAYS = 14;

/**
 * The Kitchen kit's window (Matt, 2026-12-04: the Kitchen button sent its question at once,
 * where the Grocery button opens a list; he wanted to see and change what the kit thinks is
 * in the kitchen, and the onboarding tick lists are one household's usual items, so another
 * kitchen needs its own). Shows what the kit counts as in the kitchen: the tick lists given
 * when it went on (cupboard, fridge and freezer, spice rack), where an item can be unticked,
 * a usual one ticked, or any item added; and the Grocery list's items bought in the last two
 * weeks, minus what is on the list as out. The question the button used to send sits at the
 * bottom. The tick lists are the kit's answers (kit_kitchen_answers, which sync), so a change
 * here reaches the other devices and the prompt block alike.
 *
 * Props: kit (from list_kits), userId, onClose, onAsk(text), onChanged, notify.
 */
export default function KitchenModal({ kit, userId, onClose, onAsk, onChanged, notify }) {
  const [answers, setAnswers] = useState(kit.answers || {});
  useEffect(() => { setAnswers(kit.answers || {}); }, [kit.answers]);
  const [grocery, setGrocery] = useState(null);
  const [adding, setAdding] = useState({});   // question id -> what is being typed
  const [more, setMore] = useState({});       // question id -> the unticked usual items are shown

  const lists = (kit.questions || []).filter((q) => (q.options || []).length > 0);
  const ask = (kit.prompts || []).find((p) => p.action === 'open_kitchen')?.text || 'What can I make tonight from what I have?';

  const loadGrocery = useCallback(async () => {
    try { setGrocery(await invoke('kit_items', { kitId: 'grocery', userId })); } catch (_) { setGrocery([]); }
  }, [userId]);
  useEffect(() => { loadGrocery(); }, [loadGrocery]);
  // Ticking an item under Out is the Grocery list's own tick (2026-12-05, Matt had chicken at
  // home, listed as out, and nothing here to tap): it counts as in the kitchen from today.
  const haveIt = async (item) => {
    try { await invoke('kit_set_item_state', { memoryId: item.id, state: 'bought' }); await loadGrocery(); }
    catch (e) { notify?.(`Could not change ${item.name}: ${e}`); }
  };
  useEffect(() => {
    const uns = [];
    listen('kit-items-changed', () => loadGrocery()).then((u) => uns.push(u));
    listen('zynksync-memories-updated', () => loadGrocery()).then((u) => uns.push(u));
    return () => { uns.forEach((u) => u()); };
  }, [loadGrocery]);

  const save = async (next) => {
    setAnswers(next);
    try { await invoke('set_kit_enabled', { kitId: kit.id, enabled: true, answers: next }); onChanged?.(); }
    catch (e) { notify?.(`Could not save: ${e}`); }
  };
  // Usual items keep the list's order; the user's own items follow them.
  const setItem = (q, name, on) => {
    const cur = splitList(answers[q.id]).filter((x) => x !== name);
    if (on) cur.push(name);
    const next = [...q.options.filter((o) => cur.includes(o)), ...cur.filter((x) => !q.options.includes(x))];
    save({ ...answers, [q.id]: next.join(', ') });
  };
  const add = (q) => {
    const name = (adding[q.id] || '').trim();
    if (!name) return;
    setAdding({ ...adding, [q.id]: '' });
    const usual = q.options.find((o) => o.toLowerCase() === name.toLowerCase());
    setItem(q, usual || name, true);
  };

  const today = new Date().toISOString().slice(0, 10);
  const cutoff = new Date(Date.now() - PANTRY_DAYS * 86400000).toISOString().slice(0, 10);
  const bought = (grocery || []).filter((i) => i.state === 'bought' && i.last_bought && i.last_bought >= cutoff)
    .sort((a, b) => (b.last_bought || '').localeCompare(a.last_bought || ''));
  const out = (grocery || []).filter((i) => i.state === 'needed');
  const count = lists.reduce((n, q) => n + splitList(answers[q.id]).length, 0) + bought.length;

  const sec = { color: '#bd93f9', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '14px 0 4px' };
  const line = { display: 'flex', alignItems: 'center', gap: '10px', padding: '7px 4px', borderBottom: '1px solid #2b2d3a', fontSize: '0.95rem' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem' };
  const box = { width: '22px', height: '22px', margin: 0, flexShrink: 0 };
  const linkBtn = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.8rem', padding: 0, whiteSpace: 'nowrap' };
  const when = (d) => {
    if (!d) return '';
    const days = Math.round((Date.parse(today) - Date.parse(d)) / 86400000);
    return days <= 0 ? 'today' : days === 1 ? 'yesterday' : `${days} days ago`;
  };

  return (
    <ControlsPage icon={kit.icon || '🍳'} title="Your kitchen" subtitle={count ? `${count} things in it` : 'Nothing in it yet'} accent="#50fa7b" zIndex={1200} closeLabel="Close" onClose={onClose}
      introKey="kitchen_window"
      intro={<>This is what Zynkbot believes is in your kitchen when you ask what you can make. It comes from two places. <b>The lists you ticked</b> when the kit went on: cupboard, fridge and freezer, spices. Untick what is gone and add what the lists missed. <b>The Grocery list:</b> anything you tick there counts as in the kitchen for two weeks and shows under "Got lately", and anything still on that list shows under "Out". If something under "Out" is in fact at home, tick it here. It comes off the Grocery list and shows there under "Got today".</>}>
      <div style={small}>What Zynkbot counts as in the kitchen. Untick what is gone, add what the lists missed; what you buy on the Grocery list joins by itself.</div>

      {lists.map((q) => {
        const have = splitList(answers[q.id]);
        const rest = q.options.filter((o) => !have.includes(o));
        return (
          <div key={q.id}>
            <div style={sec}>{q.label || q.text}</div>
            {have.map((name) => (
              <label key={name} style={{ ...line, cursor: 'pointer' }}>
                <input type="checkbox" checked onChange={() => setItem(q, name, false)} style={box} />
                <span>{name}</span>
              </label>
            ))}
            <div style={{ display: 'flex', gap: '8px', alignItems: 'center', marginTop: '8px' }}>
              <input type="text" value={adding[q.id] || ''} onChange={(e) => setAdding({ ...adding, [q.id]: e.target.value })} placeholder="Add something…"
                onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); add(q); } }}
                style={{ flex: 1, minWidth: 0, background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '8px 10px', fontSize: '0.9rem' }} />
              <button type="button" onClick={() => add(q)} disabled={!(adding[q.id] || '').trim()}
                style={{ background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '8px 12px', fontWeight: 'bold', cursor: 'pointer', opacity: (adding[q.id] || '').trim() ? 1 : 0.5 }}>Add</button>
              <button type="button" style={linkBtn} onClick={() => setMore({ ...more, [q.id]: !more[q.id] })}>
                {more[q.id] ? 'Hide usual items' : `Usual items${rest.length ? ` (${rest.length} more)` : ''}`}
              </button>
            </div>
            {/* The whole usual list in its fixed order, ticked ones shown ticked: a tick here adds the
                item to the list above without moving anything down here (Matt, 2026-12-04: the grid
                reshuffled under his finger when it held only the unticked ones). */}
            {more[q.id] && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px 10px', marginTop: '8px' }}>
                {q.options.map((o) => {
                  const on = have.includes(o);
                  return (
                    <label key={o} style={{ display: 'flex', alignItems: 'center', gap: '4px', fontSize: '0.85rem', cursor: 'pointer', width: 'calc(50% - 5px)', color: on ? '#9aa5c4' : '#f8f8f2' }}>
                      <input type="checkbox" checked={on} onChange={() => setItem(q, o, !on)} style={{ width: 'auto', margin: 0 }} />
                      {o}
                    </label>
                  );
                })}
              </div>
            )}
          </div>
        );
      })}

      <div style={sec}>Got lately</div>
      {grocery === null && <div style={small}>Loading…</div>}
      {grocery !== null && bought.length === 0 && <div style={small}>Nothing from the Grocery list in the last two weeks.</div>}
      {bought.map((i) => (
        <div key={i.id} style={line}><span>{i.name} <span style={small}>· {when(i.last_bought)}</span></span></div>
      ))}
      {out.length > 0 && (
        <div>
          <div style={{ ...sec, color: '#ffb86c' }}>Out, on the Grocery list</div>
          <div style={{ ...small, marginBottom: '6px' }}>Already have one of these? Tick it.</div>
          {out.map((i) => (
            <label key={i.id} style={{ ...line, cursor: 'pointer' }}>
              <input type="checkbox" checked={false} onChange={() => haveIt(i)} style={{ width: '22px', height: '22px', margin: 0, flexShrink: 0 }} />
              <span>{i.name}</span>
            </label>
          ))}
        </div>
      )}

      <button type="button" onClick={() => { onClose(); onAsk?.(ask); }}
        style={{ width: '100%', marginTop: '18px', padding: '14px', borderRadius: '10px', border: 'none', background: '#50fa7b', color: '#282a36', fontSize: '1rem', fontWeight: 'bold', cursor: 'pointer' }}>
        What can I make tonight?
      </button>
    </ControlsPage>
  );
}
