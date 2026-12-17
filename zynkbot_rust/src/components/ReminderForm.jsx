import React, { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import KitMic, { withSaid } from './KitMic';

/**
 * The reminder form of the To-do window (Matt, 2026-12-10: "Voice commands should be the
 * secondary way of creating repeating reminders. You should be able to go in and create a
 * reminder and select, like you do in a scheduling app, how often you want it to repeat,
 * some notes to go along with it, what you want the reminder to say when it's spoken").
 *
 * One form makes a reminder and changes one (`item`: the task as `kit_items` lists it). It
 * hands Rust plain fields (`todo_save_reminder`, kits::save_reminder): the name as typed,
 * a moment in seconds since 1970, a rule in the form its tag keeps ("daily@09:00",
 * "mon+thu@18:30", "other0:fri@09:00", "monthly-15@09:00", "yearly-03-03@09:00"), notes,
 * and a line to say aloud. With a rule, the day chosen is the first day it may ring.
 *
 * Props: userId, item (null for a new one), onSaved(), onCancel(), notify.
 */

export const DAYS = [['mon', 'Mon', 'Monday'], ['tue', 'Tue', 'Tuesday'], ['wed', 'Wed', 'Wednesday'], ['thu', 'Thu', 'Thursday'], ['fri', 'Fri', 'Friday'], ['sat', 'Sat', 'Saturday'], ['sun', 'Sun', 'Sunday']];
const two = (n) => String(n).padStart(2, '0');
export const dayOf = (d) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
export const clockOf = (d) => `${two(d.getHours())}:${two(d.getMinutes())}`;
/** The weekday of a "2026-12-11" day, as the rule names it. */
export const weekdayOf = (day) => DAYS[(new Date(`${day}T12:00`).getDay() + 6) % 7][0];

/** The rule the form's choices come to, or null for "Does not repeat". */
export function ruleTag({ repeat, days, date, time }) {
  if (!repeat || repeat === 'none' || !time) return null;
  const [, m, d] = (date || '').split('-').map(Number);
  const picked = DAYS.map((x) => x[0]).filter((x) => days.includes(x));
  const week = picked.length === 7 ? 'daily' : picked.join('+');
  if (repeat === 'daily') return `daily@${time}`;
  if (repeat === 'weekly') return week ? `${week}@${time}` : null;
  if (repeat === 'other') return week ? `other0:${week}@${time}` : null;
  if (repeat === 'monthly') return d ? `monthly-${d}@${time}` : null;
  if (repeat === 'yearly') return m && d ? `yearly-${two(m)}-${two(d)}@${time}` : null;
  return null;
}

/** A kept rule, as the form's choices: { repeat, days, time }. */
export function readRule(tag) {
  const [when, time] = String(tag || '').split('@');
  if (!when || !time) return { repeat: 'none', days: [], time: '' };
  if (when === 'daily') return { repeat: 'daily', days: [], time };
  if (when.startsWith('monthly-')) return { repeat: 'monthly', days: [], time };
  if (when.startsWith('yearly-')) return { repeat: 'yearly', days: [], time };
  if (when.startsWith('other')) { const days = when.split(':')[1] || ''; return { repeat: 'other', days: days === 'daily' ? DAYS.map((x) => x[0]) : days.split('+'), time }; }
  return { repeat: 'weekly', days: when.split('+'), time };
}

/** What the form shows first: an hour from now for a new reminder, the task's own for a change. */
export function startOf(item, now = new Date()) {
  const kept = readRule(item?.repeat_rule);
  const at = item?.due ? new Date(item.due * 1000) : null;
  const next = new Date(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours() + 1);
  const fresh = !item;
  return {
    name: item?.name || '',
    date: at ? dayOf(at) : fresh ? dayOf(next) : '',
    time: kept.time || (at ? clockOf(at) : fresh ? clockOf(next) : ''),
    repeat: kept.repeat,
    days: kept.days,
    note: item?.note || '',
    say: item?.say || '',
  };
}

export default function ReminderForm({ userId, item, onSaved, onCancel, notify }) {
  const [f, setF] = useState(() => startOf(item));
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState('');
  const set = (k) => (e) => { const v = e?.target ? e.target.value : e; setF((x) => ({ ...x, [k]: v })); setProblem(''); };
  const weekly = f.repeat === 'weekly' || f.repeat === 'other';
  // Choosing "every week" with no day picked yet takes the day of the date shown.
  const setRepeat = (e) => {
    const repeat = e.target.value;
    setF((x) => {
      const day = x.date || dayOf(new Date());
      const needs = (repeat === 'weekly' || repeat === 'other') && x.days.length === 0;
      return { ...x, repeat, date: repeat === 'none' ? x.date : day, days: needs ? [weekdayOf(day)] : x.days };
    });
    setProblem('');
  };
  const toggleDay = (d) => { setF((x) => ({ ...x, days: x.days.includes(d) ? x.days.filter((y) => y !== d) : [...x.days, d] })); setProblem(''); };

  const save = async () => {
    const name = f.name.trim();
    if (busy) return;
    if (!name) { setProblem('Give the reminder a name.'); return; }
    const repeats = f.repeat !== 'none';
    if (repeats && !f.time) { setProblem('Choose a time for it to ring.'); return; }
    if (weekly && f.days.length === 0) { setProblem('Choose at least one day of the week.'); return; }
    if (!repeats && f.date && !f.time) { setProblem('Choose a time, or clear the day for a task with no reminder.'); return; }
    // A browser without its own day and time pickers hands over whatever was typed.
    if (f.date && !/^\d{4}-\d{2}-\d{2}$/.test(f.date)) { setProblem('Write the day as year-month-day, like 2027-01-31.'); return; }
    if (f.time && !/^\d{2}:\d{2}$/.test(f.time)) { setProblem('Write the time as hours and minutes on the 24-hour clock, like 18:30.'); return; }
    // A time with no day is today, or tomorrow when that time has gone by.
    let at = null;
    if (f.time) {
      const day = f.date || dayOf(new Date());
      let moment = new Date(`${day}T${f.time}`);
      if (!f.date && moment.getTime() <= Date.now()) moment = new Date(moment.getTime() + 86400000);
      at = Math.floor(moment.getTime() / 1000);
    }
    if (!repeats && at && at * 1000 <= Date.now() && at !== item?.due) { setProblem('That time has already passed.'); return; }
    const repeat = ruleTag({ ...f, date: f.date || dayOf(new Date()) });
    setBusy(true);
    try {
      await invoke('todo_save_reminder', { userId, memoryId: item?.id ?? null, form: { name, at, repeat, note: f.note.trim() || null, say: f.say.trim() || null } });
      onSaved?.();
    } catch (e) { setProblem(String(e)); notify?.(`Could not save "${name}": ${e}`); }
    finally { setBusy(false); }
  };

  const field = { background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '10px 12px', fontSize: '0.95rem', minWidth: 0, boxSizing: 'border-box', colorScheme: 'dark' };
  const label = { display: 'block', color: '#9aa5c4', fontSize: '0.8rem', margin: '12px 0 4px' };
  const dayBtn = (on) => ({ background: on ? '#bd93f9' : '#282a36', color: on ? '#282a36' : '#f8f8f2', border: '1px solid #44475a', borderRadius: '8px', padding: '8px 0', flex: 1, minWidth: '40px', cursor: 'pointer', fontWeight: on ? 'bold' : 'normal' });
  const [, m, d] = (f.date || '').split('-').map(Number);
  const hint = f.repeat === 'monthly' && d ? `On day ${d} of every month.${d > 28 ? ' In a shorter month, on its last day.' : ''}`
    : f.repeat === 'yearly' && m && d ? `Every year on ${new Date(2024, m - 1, d).toLocaleDateString([], { month: 'long', day: 'numeric' })}.`
    : f.repeat === 'other' ? 'Every second week, starting with the first of these days on or after the day above.' : '';

  return (
    <div role="group" aria-label={item ? `Change "${item.name}"` : 'New reminder'} style={{ background: '#1e1f29', border: '1px solid #44475a', borderRadius: '12px', padding: '4px 14px 14px', margin: '8px 0 12px' }}>
      <label style={label} htmlFor="rf-name">What to be reminded of</label>
      <div style={{ display: 'flex', gap: '8px' }}>
        <input id="rf-name" type="text" value={f.name} onChange={set('name')} placeholder="Take the bins out" style={{ ...field, flex: 1 }} />
        <KitMic onText={(t) => setF((x) => ({ ...x, name: withSaid(x.name, t) }))} />
      </div>

      <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
        <div style={{ flex: 1, minWidth: '130px' }}>
          <label style={label} htmlFor="rf-date">{f.repeat === 'none' ? 'Day' : 'Starting'}</label>
          <input id="rf-date" type="date" value={f.date} onChange={set('date')} style={{ ...field, width: '100%' }} />
        </div>
        <div style={{ flex: 1, minWidth: '110px' }}>
          <label style={label} htmlFor="rf-time">Time</label>
          <input id="rf-time" type="time" value={f.time} onChange={set('time')} style={{ ...field, width: '100%' }} />
        </div>
      </div>

      <label style={label} htmlFor="rf-repeat">Repeat</label>
      <select className="dark-select" id="rf-repeat" value={f.repeat} onChange={setRepeat} style={{ ...field, width: '100%' }}>
        <option value="none">Does not repeat</option>
        <option value="daily">Every day</option>
        <option value="weekly">Every week</option>
        <option value="other">Every other week</option>
        <option value="monthly">Every month</option>
        <option value="yearly">Every year</option>
      </select>
      {weekly && (
        <div style={{ display: 'flex', gap: '4px', marginTop: '8px', flexWrap: 'wrap' }} role="group" aria-label="Days of the week">
          {DAYS.map(([id, short, long]) => (
            <button key={id} type="button" aria-label={long} aria-pressed={f.days.includes(id)} onClick={() => toggleDay(id)} style={dayBtn(f.days.includes(id))}>{short}</button>
          ))}
        </div>
      )}
      {hint && <div style={{ color: '#9aa5c4', fontSize: '0.8rem', marginTop: '6px' }}>{hint}</div>}

      <label style={label} htmlFor="rf-note">Notes</label>
      <textarea id="rf-note" value={f.note} onChange={set('note')} rows={2} maxLength={500} placeholder="Shown with the reminder" style={{ ...field, width: '100%', resize: 'vertical', fontFamily: 'inherit' }} />

      <label style={label} htmlFor="rf-say">What it says aloud when it rings</label>
      <input id="rf-say" type="text" value={f.say} onChange={set('say')} maxLength={200} placeholder={`Reminder: ${f.name.trim().replace(/[. ]+$/, '') || 'take the bins out'}.`} style={{ ...field, width: '100%' }} />

      {problem && <div role="alert" style={{ color: '#ffb86c', fontSize: '0.85rem', marginTop: '10px' }}>{problem}</div>}
      <div style={{ display: 'flex', gap: '8px', marginTop: '14px' }}>
        <button type="button" onClick={save} disabled={busy} style={{ background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '8px', padding: '10px 18px', fontWeight: 'bold', cursor: 'pointer' }}>{item ? 'Save' : 'Save reminder'}</button>
        <button type="button" onClick={onCancel} style={{ background: '#44475a', color: '#f8f8f2', border: 'none', borderRadius: '8px', padding: '10px 18px', cursor: 'pointer' }}>Cancel</button>
      </div>
    </div>
  );
}
