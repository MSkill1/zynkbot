import React, { useEffect, useState, useCallback } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import ControlsPage from './ControlsPage';
import { localDay } from './GroceryListModal';
import { dueWords } from '../utils/zynkTimer';

/**
 * The To-do list's window (Matt, 2026-12-06: "a to-do list or a task list. That should go
 * in the slide out along with the kits and snap-ins"). The kit is on from the first day and
 * is built the way Grocery is: a task is a memory row in the `todo` namespace, so a change
 * made here reaches the other devices like any memory, and "add call the dentist to my
 * to-do list" in the conversation lands here. Three parts: what is to do, each with a tick
 * box; "Done", with a way to put a task back and to clear the lot; and "Taken off the
 * list", which keeps a removal for a week in case it was a mistake, as the Grocery list
 * does.
 *
 * A task with a time (2026-12-07; "walk at 1 pm today", typed here or said) shows the time
 * under its words and reminds at that time: the phone rings like an alarm with the task on
 * the screen, the computer rings while the app is open. The time is read by Rust (todo.rs)
 * and comes back as `due`, seconds since 1970. "Clear time" keeps the task and drops the
 * reminder; ticking the task or taking it off drops it too.
 *
 * Props: kit (from list_kits), userId, onClose, notify.
 */
export default function TodoModal({ kit, userId, onClose, notify }) {
  const [items, setItems] = useState(null);
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try { setItems(await invoke('kit_items', { kitId: kit.id, userId })); }
    catch (e) { notify?.(`Could not load the list: ${e}`); }
  }, [kit.id, userId, notify]);
  useEffect(() => { load(); }, [load]);
  useEffect(() => {
    const uns = [];
    listen('kit-items-changed', () => load()).then((u) => uns.push(u));
    listen('zynksync-memories-updated', () => load()).then((u) => uns.push(u));
    return () => { uns.forEach((u) => u()); };
  }, [load]);

  const setState = async (item, state) => {
    try { await invoke('kit_set_item_state', { memoryId: item.id, state }); await load(); }
    catch (e) { notify?.(`Could not change "${item.name}": ${e}`); }
  };
  const remove = async (item) => {
    try { await invoke('kit_remove_item', { memoryId: item.id }); await load(); }
    catch (e) { notify?.(`Could not remove "${item.name}": ${e}`); }
  };
  const forget = async (list) => {
    try { for (const i of list) await invoke('kit_forget_item', { memoryId: i.id }); await load(); }
    catch (e) { notify?.(`Could not clear: ${e}`); }
  };
  const clearTime = async (item) => {
    try { await invoke('todo_clear_time', { memoryId: item.id }); await load(); }
    catch (e) { notify?.(`Could not clear the time of "${item.name}": ${e}`); }
  };
  const add = async () => {
    const name = text.trim();
    if (!name || busy) return;
    setBusy(true);
    try { await invoke('kit_add_item', { kitId: kit.id, userId, name, section: null, quantity: null }); setText(''); await load(); }
    catch (e) { notify?.(`Could not add "${name}": ${e}`); }
    finally { setBusy(false); }
  };

  const today = localDay();
  const todo = (items || []).filter((i) => i.state === 'needed');
  const done = (items || []).filter((i) => i.state === 'bought').sort((a, b) => (b.last_bought || '').localeCompare(a.last_bought || '') || b.id - a.id);
  const weekAgo = Date.now() - 7 * 86400000;
  const removed = (items || []).filter((i) => i.state === 'removed' && Date.parse((i.updated_at || i.created_at || '').replace(' ', 'T') + 'Z') > weekAgo);
  const when = (d) => {
    if (!d) return '';
    const days = Math.round((Date.parse(today) - Date.parse(d)) / 86400000);
    return days <= 0 ? 'today' : days === 1 ? 'yesterday' : days < 14 ? `${days} days ago` : `${Math.round(days / 7)} weeks ago`;
  };

  const sec = { color: '#bd93f9', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '14px 0 4px', display: 'flex', alignItems: 'center', gap: '10px' };
  const line = { display: 'flex', alignItems: 'center', gap: '10px', padding: '9px 4px', borderBottom: '1px solid #2b2d3a', fontSize: '0.95rem' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem' };
  const x = { background: 'none', border: 'none', color: '#6272a4', cursor: 'pointer', fontSize: '1rem', padding: '0 4px', marginLeft: 'auto' };
  const link = { background: 'none', border: 'none', color: '#8be9fd', cursor: 'pointer', font: 'inherit', fontSize: '0.75rem', padding: 0, marginLeft: 'auto', textTransform: 'none', letterSpacing: 0 };
  const box = { width: '22px', height: '22px', margin: 0, flexShrink: 0 };

  return (
    <ControlsPage icon={kit.icon || '✅'} title="To-do list" subtitle={todo.length === 0 ? 'Nothing to do' : todo.length === 1 ? '1 thing to do' : `${todo.length} things to do`} onClose={onClose}
      introKey="todo_list"
      intro={<>This is your to-do list. Add a task in the box, or say it: "Hey Zynk, add call the dentist to my to-do list." <b>Tick a task when it is done.</b> It moves to "Done", where "Put back" returns it to the list. The ✕ takes a task off; "Taken off the list" keeps it for a week in case that was a mistake. Things to buy belong on the Grocery list. <b>Give a task a time and Zynkbot reminds you:</b> "walk at 1 pm today".</>}>
      <div style={{ display: 'flex', gap: '8px', marginBottom: '6px' }}>
        <input type="text" value={text} onChange={(e) => setText(e.target.value)} placeholder="Something to do… (add a time to be reminded)" aria-label="Something to do"
          onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); add(); } }}
          style={{ flex: 1, minWidth: 0, background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '10px 12px', fontSize: '0.95rem' }} />
        <button type="button" onClick={add} disabled={busy || !text.trim()}
          style={{ background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '10px 14px', fontWeight: 'bold', cursor: 'pointer', opacity: text.trim() ? 1 : 0.5 }}>Add</button>
      </div>
      <div style={small}>Or say it: "Hey Zynk, remind me to walk at 1 pm."</div>

      {items === null && <div style={{ ...small, marginTop: '12px' }}>Loading…</div>}
      {items !== null && todo.length === 0 && <div style={{ ...small, marginTop: '16px' }}>{done.length ? 'Everything is done.' : 'The list is empty. Add something above, or tell Zynkbot what you have to do.'}</div>}

      {todo.map((i) => (
        <label key={i.id} style={{ ...line, cursor: 'pointer' }}>
          <input type="checkbox" checked={false} onChange={() => setState(i, 'bought')} aria-label={`Done: ${i.name}`} style={box} />
          <span style={{ overflowWrap: 'anywhere' }}>
            {i.name}
            {i.due && (
              <span style={{ display: 'block', ...small, color: i.due * 1000 < Date.now() ? '#ffb86c' : '#9aa5c4' }}>
                <Icon name="alarm" /> {i.due * 1000 < Date.now() ? 'was ' : ''}{dueWords(i.due)}
                <button type="button" style={{ ...link, marginLeft: '10px' }} aria-label={`Clear the time of "${i.name}"`} onClick={(e) => { e.preventDefault(); clearTime(i); }}>Clear time</button>
              </span>
            )}
          </span>
          <button type="button" style={x} title="Take it off the list" aria-label={`Take "${i.name}" off the list`} onClick={(e) => { e.preventDefault(); remove(i); }}><Icon name="close" /></button>
        </label>
      ))}

      {done.length > 0 && (
        <div>
          <div style={{ ...sec, color: '#50fa7b' }}>Done<button type="button" style={link} onClick={() => forget(done)}>Clear done</button></div>
          {done.slice(0, 30).map((i) => (
            <div key={i.id} style={{ ...line, fontSize: '0.88rem', opacity: 0.8 }}>
              <button type="button" title="Put it back on the list" aria-label={`Put "${i.name}" back on the list`} onClick={() => setState(i, 'needed')}
                style={{ background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '0 10px', height: '26px', cursor: 'pointer', flexShrink: 0 }}>Put back</button>
              <span style={{ overflowWrap: 'anywhere' }}><span style={{ textDecoration: 'line-through' }}>{i.name}</span> <span style={small}>· {when(i.last_bought)}</span></span>
            </div>
          ))}
        </div>
      )}

      {removed.length > 0 && (
        <div>
          <div style={{ ...sec, color: '#ffb86c' }}>Taken off the list</div>
          {removed.map((i) => (
            <div key={i.id} style={{ ...line, fontSize: '0.88rem' }}>
              <button type="button" title="Put it back on the list" onClick={() => setState(i, 'needed')}
                style={{ background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '0 10px', height: '26px', cursor: 'pointer', flexShrink: 0 }}>Put back</button>
              <span style={{ overflowWrap: 'anywhere' }}>{i.name}</span>
              <button type="button" style={x} title="Forget this task" aria-label={`Forget "${i.name}"`} onClick={() => forget([i])}><Icon name="close" /></button>
            </div>
          ))}
        </div>
      )}
    </ControlsPage>
  );
}
