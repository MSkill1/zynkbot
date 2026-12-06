import React, { useEffect, useState, useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import ControlsPage from './ControlsPage';
import { localDay } from './GroceryListModal';

const ASKED_KEY = 'zynkbot_cart_asked_day';

/**
 * "Did you finish shopping?" (Matt, 2026-12-06): things ticked into the Grocery list's cart
 * stay out of the kitchen until "Done shopping" is tapped. If the cart still holds things
 * from an earlier day when the app is opened or comes back to the front, this card asks,
 * once a day; nothing is marked bought without an answer. "Not yet" leaves the cart as it
 * is and the question comes back tomorrow.
 *
 * Props: on (the Grocery kit is enabled), userId, notify.
 */
export default function CartReminder({ on, userId, notify }) {
  const [left, setLeft] = useState(null);   // the items left in the cart, when the card is up

  const check = useCallback(async () => {
    if (!on || !userId) return;
    const today = localDay();
    try { if (localStorage.getItem(ASKED_KEY) === today) return; } catch (_) {}
    try {
      const items = await invoke('kit_items', { kitId: 'grocery', userId });
      const old = (items || []).filter((i) => i.state === 'needed' && i.cart_since && i.cart_since < today);
      if (old.length) setLeft(old);
    } catch (_) {}
  }, [on, userId]);

  useEffect(() => {
    check();
    const onShow = () => { if (document.visibilityState === 'visible') check(); };
    document.addEventListener('visibilitychange', onShow);
    window.addEventListener('focus', check);
    return () => { document.removeEventListener('visibilitychange', onShow); window.removeEventListener('focus', check); };
  }, [check]);

  if (!left) return null;
  const asked = () => { try { localStorage.setItem(ASKED_KEY, localDay()); } catch (_) {} setLeft(null); };
  const yes = async () => {
    try {
      const n = await invoke('kit_finish_shopping', { kitId: 'grocery', userId });
      notify?.(n === 1 ? '1 thing marked as bought. It is in your kitchen now.' : `${n} things marked as bought. They are in your kitchen now.`);
    } catch (e) { notify?.(`Could not finish: ${e}`); }
    asked();
  };
  const names = left.map((i) => i.name);
  const btn = { flex: 1, padding: '12px', borderRadius: '10px', border: 'none', fontSize: '0.95rem', fontWeight: 'bold', cursor: 'pointer' };

  return (
    <ControlsPage icon="🛒" title="Did you finish shopping?" accent="#50fa7b" size="small" zIndex={2400} dismissOnOutside={false} closeLabel="Not yet" onClose={asked}>
      <p style={{ margin: '0 0 8px' }}>
        {names.length === 1 ? 'One thing is still in your cart' : `${names.length} things are still in your cart`} on the Grocery list: {names.join(', ')}.
      </p>
      <p style={{ margin: '0 0 14px' }}>Should I mark {names.length === 1 ? 'it' : 'them'} as bought and in your kitchen?</p>
      <div style={{ display: 'flex', gap: '10px' }}>
        <button type="button" onClick={yes} style={{ ...btn, background: '#50fa7b', color: '#282a36' }}>Yes, I bought {names.length === 1 ? 'it' : 'them'}</button>
        <button type="button" onClick={asked} style={{ ...btn, background: '#44475a', color: '#f8f8f2' }}>Not yet</button>
      </div>
    </ControlsPage>
  );
}
