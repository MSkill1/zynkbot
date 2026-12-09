import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import * as desktopTimer from '../utils/zynkTimer';

/**
 * To-do tasks with a time, on a computer (Matt, 2026-12-07: "walk at 1 p.m. today ... a
 * reminder for that with a pop-up that says what the alarm is for"). The page asks Rust
 * which tasks have a time still ahead (`todo_due`) and hands them to zynkTimer.js, which
 * rings and shows the task when its time comes: at the start, once a minute, when a list
 * changes here or by sync, and when a reply has finished (`tick`).
 *
 * On the phone this does nothing: Rust hands the same list straight to ZynkTimer.kt,
 * which sets exact alarms that ring with the app closed.
 */
const onPhone = () => !!(typeof window !== 'undefined' && window.VoiceCommandBridge?.timerState);
const pull = () => Promise.resolve().then(() => invoke('todo_due')).then((l) => desktopTimer.setReminders(Array.isArray(l) ? l : [])).catch(() => {});

export default function useTodoReminders(tick) {
  useEffect(() => {
    if (onPhone()) return undefined;
    let live = true;
    const go = () => { if (live) pull(); };
    go();
    const every = setInterval(go, 60000);
    const uns = [];
    ['kit-items-changed', 'zynksync-memories-updated'].forEach((name) => {
      Promise.resolve().then(() => listen(name, go)).then((u) => { if (typeof u !== 'function') return; if (live) uns.push(u); else u(); }).catch(() => {});
    });
    // A ring stopped by hand on another device stops here too (KI-151).
    Promise.resolve().then(() => listen('todo-ring-stopped', (e) => { if (live && e?.payload) desktopTimer.reminderStoppedElsewhere(e.payload.at); }))
      .then((u) => { if (typeof u !== 'function') return; if (live) uns.push(u); else u(); }).catch(() => {});
    return () => { live = false; clearInterval(every); uns.forEach((u) => u()); };
  }, []);
  useEffect(() => { if (!onPhone()) pull(); }, [tick]);
}
