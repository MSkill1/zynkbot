import React, { useEffect, useState, useCallback } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import ControlsPage from './ControlsPage';
import { KitVoiceButton } from './VoiceCommands';
import KitMic, { withSaid } from './KitMic';
import { storedTime } from '../utils/storedTime';

/** The local day as YYYY-MM-DD, the form the kit's dates are kept in (kits.rs uses local time). */
export const localDay = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** The day a row's stored time falls on, on this device's clock. The stored time is world
 *  time: cut at its tenth character, an item taken off the list in the evening carried the
 *  next day's date, and "removed today" stayed for a day too long (2026-12-23). */
export const localDayOf = (stamp) => {
  const t = storedTime(stamp);
  return Number.isNaN(t) ? '' : localDay(new Date(t));
};

/**
 * The list window of a kit with actions (the Grocery kit, 2026-11-27). Three parts, top to
 * bottom (Matt, 2026-12-06, after "Got today" and unticking meant different things in the
 * two kit windows): the list to buy, grouped by section in store order, a tick box each; a
 * tick in the store moves the item to "In the cart", where unticking puts it back; "Done
 * shopping" marks everything in the cart as bought, and only then does the Kitchen kit
 * count it as in the kitchen. "Bought before" below shows what has been bought, with when,
 * and a + to put it back on the list. An item in the cart is still a needed item to every
 * other reader (kits.rs), so a forgotten "Done shopping" loses nothing; CartReminder asks
 * about it the next day. Items are memories, so a change made here reaches the other
 * devices like any other memory. A removal, by a reply or by the ✕ here, keeps the item
 * for a week under "Taken off the list" with a Put back button, so a wrong one is caught
 * (KI-114, Matt 2026-11-28); the ✕ on a row there forgets the item for good. The "What is
 * this?" card says how the list works and how it and the Kitchen kit feed each other.
 *
 * Props: kit (from list_kits), userId, onClose, notify.
 */
export default function GroceryListModal({ kit, userId, onClose, notify }) {
  const [items, setItems] = useState(null);
  const [newItem, setNewItem] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try { setItems(await invoke('kit_items', { kitId: kit.id, userId })); }
    catch (e) { notify?.(`Could not load the list: ${e}`); }
  }, [kit.id, userId, notify]);

  useEffect(() => { load(); }, [load]);
  useEffect(() => {
    // A change made by a reply here, or by another device through sync, redraws the list.
    const uns = [];
    listen('kit-items-changed', () => load()).then((u) => uns.push(u));
    listen('zynksync-memories-updated', () => load()).then((u) => uns.push(u));
    return () => { uns.forEach((u) => u()); };
  }, [load]);

  const setState = async (item, state) => {
    try { await invoke('kit_set_item_state', { memoryId: item.id, state }); await load(); }
    catch (e) { notify?.(`Could not change ${item.name}: ${e}`); }
  };
  const remove = async (item) => {
    try { await invoke('kit_remove_item', { memoryId: item.id }); await load(); }
    catch (e) { notify?.(`Could not remove ${item.name}: ${e}`); }
  };
  const doneShopping = async () => {
    try {
      const n = await invoke('kit_finish_shopping', { kitId: kit.id, userId });
      notify?.(n === 1 ? '1 thing marked as bought. It is in your kitchen now.' : `${n} things marked as bought. They are in your kitchen now.`);
      await load();
    } catch (e) { notify?.(`Could not finish: ${e}`); }
  };
  const forget = async (item) => {
    try { await invoke('kit_forget_item', { memoryId: item.id }); await load(); }
    catch (e) { notify?.(`Could not forget ${item.name}: ${e}`); }
  };
  // How many to get (Matt, 2026-12-07: "if I want to add Powerade 0, I want to make it 2
  // counts"). Plus and minus on each item; one is the plain item with no number shown. An
  // amount in words ("two pounds", from how it was said) is shown as it is and not counted.
  const countOf = (i) => (!i.quantity ? 1 : /^\d{1,3}$/.test(String(i.quantity).trim()) ? parseInt(i.quantity, 10) : null);
  const setCount = async (item, n) => {
    try { await invoke('kit_set_quantity', { memoryId: item.id, quantity: n > 1 ? String(n) : null }); await load(); }
    catch (e) { notify?.(`Could not change how many of ${item.name}: ${e}`); }
  };
  const add = async () => {
    const name = newItem.trim();
    if (!name || busy) return;
    setBusy(true);
    try { await invoke('kit_add_item', { kitId: kit.id, userId, name, section: null, quantity: null }); setNewItem(''); await load(); }
    catch (e) { notify?.(`Could not add ${name}: ${e}`); }
    finally { setBusy(false); }
  };

  const sections = kit.sections?.length ? kit.sections : ['other'];
  const needed = (items || []).filter((i) => i.state === 'needed' && !i.cart_since);
  const today = localDay();
  const inCart = (items || []).filter((i) => i.state === 'needed' && i.cart_since);
  const weekAgo = Date.now() - 7 * 86400000;
  const removed = (items || []).filter((i) => i.state === 'removed' && storedTime(i.updated_at || i.created_at) > weekAgo);
  // Newest purchase first, so what "Done shopping" just moved is at the top.
  const usual = (items || []).filter((i) => i.state === 'bought')
    .sort((a, b) => (b.last_bought || '').localeCompare(a.last_bought || '') || (b.bought_count - a.bought_count));
  const bySection = sections.map((s) => [s, needed.filter((i) => i.section === s)]).filter(([, v]) => v.length);
  const stray = needed.filter((i) => !sections.includes(i.section));
  if (stray.length) bySection.push(['other', stray]);

  const sec = { color: '#bd93f9', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '12px 0 4px' };
  const line = { display: 'flex', alignItems: 'center', gap: '10px', padding: '8px 4px', borderBottom: '1px solid #2b2d3a', fontSize: '0.95rem' };
  const small = { color: '#9aa5c4', fontSize: '0.8rem' };
  const x = { background: 'none', border: 'none', color: '#6272a4', cursor: 'pointer', fontSize: '1rem', padding: '0 4px', marginLeft: 'auto' };
  const step = { background: '#282a36', border: '1px solid #44475a', color: '#f8f8f2', cursor: 'pointer', fontSize: '1rem', lineHeight: 1, width: '30px', height: '30px', borderRadius: '8px', padding: 0, flexShrink: 0 };
  const when = (d) => {
    if (!d) return '';
    const days = Math.round((Date.parse(today) - Date.parse(d)) / 86400000);
    return days <= 0 ? 'today' : days === 1 ? 'yesterday' : days < 14 ? `${days} days ago` : days < 60 ? `${Math.round(days / 7)} weeks ago` : `${Math.round(days / 30)} months ago`;
  };

  return (
    <ControlsPage icon={kit.icon || '🛒'} tour="grocery" title={`${kit.name} list`} subtitle={(needed.length ? `${needed.length} to get` : 'Nothing to get') + (inCart.length ? `, ${inCart.length} in the cart` : '')} accent="#50fa7b" zIndex={1200} closeLabel="Close" onClose={onClose}
      introKey="grocery_list"
      intro={<>This is your shopping list. Add an item in the box, or say it: "Hey Zynk, add milk to the grocery list." <b>In the store, check an item off when it is in your cart.</b> It moves to "In the cart"; uncheck it there to put it back. When you have paid, tap <b>Done shopping</b>: everything in the cart is marked as bought and moves to "Bought before", where the + puts an item back on the list. "Taken off the list" keeps what was removed in the last week in case it was a mistake: "Put back" restores it and ✕ forgets it. <b>The Kitchen kit shares this list.</b> If you use it, a box you check in the Kitchen window puts that item here, and what you buy here counts as in your kitchen once you tap Done shopping.</>}>
      <KitVoiceButton section="Grocery kit" />
      <div style={{ display: 'flex', gap: '8px', marginBottom: '6px' }}>
        <input type="text" value={newItem} onChange={(e) => setNewItem(e.target.value)} placeholder="Add something… (2 Powerade for two)"
          onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); add(); } }}
          style={{ flex: 1, minWidth: 0, background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '10px 12px', fontSize: '0.95rem' }} />
        <KitMic onText={(t) => setNewItem((x) => withSaid(x, t))} />
        <button type="button" onClick={add} disabled={busy || !newItem.trim()}
          style={{ background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '10px 14px', fontWeight: 'bold', cursor: 'pointer', opacity: newItem.trim() ? 1 : 0.5 }}>Add</button>
      </div>
      <div style={small}>Or say it: "Hey Zynk, add milk to the grocery list." Section and quantity come from how you say it.</div>

      {items === null && <div style={{ ...small, marginTop: '12px' }}>Loading…</div>}
      {items !== null && needed.length === 0 && <div style={{ ...small, marginTop: '16px' }}>{inCart.length ? 'Everything on the list is in the cart.' : 'The list is empty. Add something above, or say "add milk to the grocery list".'}</div>}

      {bySection.map(([s, list]) => (
        <div key={s}>
          <div style={sec}>{s}</div>
          {list.map((i) => (
            <label key={i.id} style={{ ...line, cursor: 'pointer' }}>
              <input type="checkbox" checked={false} onChange={() => setState(i, 'cart')} style={{ width: '22px', height: '22px', margin: 0, flexShrink: 0 }} />
              {/* Running low (KI-165, 2026-12-09): on the list while there is still some at home. */}
              <span>{i.name}{countOf(i) > 1 ? <b> ×{countOf(i)}</b> : null}{i.quantity && countOf(i) === null ? <span style={small}> · {i.quantity}</span> : null}{i.price ? <span style={small}> · {i.price}</span> : null}{i.low ? <span style={small}> · running low</span> : null}</span>
              {countOf(i) !== null && (
                <span style={{ display: 'flex', gap: '6px', marginLeft: 'auto' }}>
                  {countOf(i) > 1 && <button type="button" style={step} aria-label={`One fewer ${i.name}`} onClick={(e) => { e.preventDefault(); setCount(i, countOf(i) - 1); }}>−</button>}
                  <button type="button" style={step} aria-label={`One more ${i.name}`} onClick={(e) => { e.preventDefault(); setCount(i, countOf(i) + 1); }}>+</button>
                </span>
              )}
              <button type="button" style={countOf(i) !== null ? { ...x, marginLeft: '4px' } : x} title="Remove from the list" onClick={() => remove(i)}><Icon name="close" /></button>
            </label>
          ))}
        </div>
      ))}

      {inCart.length > 0 && (
        <div>
          <div style={{ ...sec, color: '#50fa7b' }}>In the cart</div>
          {inCart.map((i) => (
            <label key={i.id} style={{ ...line, cursor: 'pointer', opacity: 0.75 }}>
              <input type="checkbox" checked onChange={() => setState(i, 'needed')} style={{ width: '22px', height: '22px', margin: 0, flexShrink: 0 }} />
              <span style={{ textDecoration: 'line-through' }}>{i.name}</span>
            </label>
          ))}
          <button type="button" onClick={doneShopping}
            style={{ width: '100%', marginTop: '12px', padding: '14px', borderRadius: '10px', border: 'none', background: '#50fa7b', color: '#282a36', fontSize: '1rem', fontWeight: 'bold', cursor: 'pointer' }}>
            Done shopping
          </button>
          <div style={{ ...small, marginTop: '4px' }}>Marks what is in the cart as bought.</div>
        </div>
      )}

      {removed.length > 0 && (
        <div>
          <div style={{ ...sec, color: '#ffb86c' }}>Taken off the list</div>
          {removed.map((i) => (
            <div key={i.id} style={{ ...line, fontSize: '0.88rem' }}>
              <button type="button" title="Put it back on the list" onClick={() => setState(i, 'needed')}
                style={{ background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', padding: '0 10px', height: '26px', cursor: 'pointer', flexShrink: 0 }}>Put back</button>
              <span>{i.name} <span style={small}>· removed {when(localDayOf(i.updated_at))}</span></span>
              <button type="button" style={x} title="Forget this item" aria-label={`Forget ${i.name}`} onClick={() => forget(i)}><Icon name="close" /></button>
            </div>
          ))}
        </div>
      )}

      {usual.length > 0 && (
        <div>
          <div style={{ ...sec, color: '#9aa5c4' }}>Bought before</div>
          {usual.slice(0, 30).map((i) => (
            <div key={i.id} style={{ ...line, fontSize: '0.88rem' }}>
              <button type="button" title="Put it back on the list" onClick={() => setState(i, 'needed')}
                style={{ background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '6px', width: '26px', height: '26px', cursor: 'pointer', flexShrink: 0 }}>+</button>
              <span>{i.name} <span style={small}>· bought {when(i.last_bought)}{i.bought_count > 1 ? `, ${i.bought_count} times` : ''}</span></span>
              <button type="button" style={x} title="Forget this item" onClick={() => remove(i)}><Icon name="close" /></button>
            </div>
          ))}
        </div>
      )}

    </ControlsPage>
  );
}
