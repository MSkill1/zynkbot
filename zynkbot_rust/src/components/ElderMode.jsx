import React, { useEffect, useRef, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import ChatMessage from './ChatMessage';
import VoiceButton from './VoiceButton';
import '../styles/ElderMode.css';

// Elder mode's simple first screen (2026-12-22, branch `elder`; Matt's plan in the roadmap,
// "What an 80-year-old meets on the first day"). While the mode is on, this stands in place
// of the usual main page: a few large buttons, and a plain conversation behind the first of
// them. Reminders and the grocery list open the windows the To-do and Grocery kits already
// have. None of the app's own words is shown (kits, snap-ins, models, ZynkSync); all of that
// is behind "Everything else", which opens the usual app.
//
// The person to call is typed in once by whoever sets the device up and is kept on this
// device only (localStorage): a name and a phone number. Decided 2026-12-23 (Matt) and not
// built yet: the person to call is shared among the person's paired devices.
//
// `ring` is the usual app's Stop button for a ringing timer, alarm or reminder, and its line
// for a reminder that has rung (App.jsx, ringNotice). Both views show it at the top.

const CONTACT_KEY = 'zynkbot_elder_contact';
export const readContact = () => {
  try {
    const c = JSON.parse(localStorage.getItem(CONTACT_KEY) || 'null');
    return c && typeof c.name === 'string' && typeof c.phone === 'string' && c.name.trim() && c.phone.trim() ? { name: c.name.trim(), phone: c.phone.trim() } : null;
  } catch (_) { return null; }
};
const writeContact = (c) => {
  try { if (c) localStorage.setItem(CONTACT_KEY, JSON.stringify(c)); else localStorage.removeItem(CONTACT_KEY); } catch (_) { /* kept for this visit only */ }
};
// What a phone can dial: the digits, with a leading plus kept.
export const dialable = (phone) => { const p = String(phone || '').trim(); return (p.startsWith('+') ? '+' : '') + p.replace(/\D/g, ''); };

function ContactForm({ contact, onSave, onCancel }) {
  const [name, setName] = useState(contact?.name || '');
  const [phone, setPhone] = useState(contact?.phone || '');
  const ready = name.trim() && dialable(phone).replace('+', '').length >= 3;
  return (
    <div className="elder-card" role="group" aria-label="The person to call">
      <p>The Call button on this screen rings one person, for example the family member who set this up.</p>
      <label htmlFor="elder-contact-name">Their name</label>
      <input id="elder-contact-name" type="text" value={name} onChange={(e) => setName(e.target.value)} maxLength={40} />
      <label htmlFor="elder-contact-phone">Their phone number</label>
      <input id="elder-contact-phone" type="tel" value={phone} onChange={(e) => setPhone(e.target.value)} maxLength={30} />
      <div className="elder-row">
        <button type="button" className="elder-btn elder-btn-go" disabled={!ready} onClick={() => onSave({ name: name.trim(), phone: phone.trim() })}>Save</button>
        {contact && <button type="button" className="elder-btn" onClick={() => onSave(null)}>Take the Call button away</button>}
        <button type="button" className="elder-btn" onClick={onCancel}>Cancel</button>
      </div>
    </div>
  );
}

export default function ElderMode({
  userName, messages, isLoading, waiting, onStop, ring,
  input, setInput, inputRef, onSend,
  voiceButtonRef, onTranscript, onLive,
  onExecuteWebSearch, sessionId, userId,
  onReminders, onGrocery, onEverything,
  onPhone, heyZynkOn, onHeyZynkOff,
}) {
  const [view, setView] = useState('home');
  const [contact, setContact] = useState(readContact);
  const [settingUp, setSettingUp] = useState(false);
  const [number, setNumber] = useState(false);   // on a computer the Call button shows the number
  const endRef = useRef(null);
  useEffect(() => { if (view === 'talk') endRef.current?.scrollIntoView?.({ block: 'end' }); }, [view, messages, waiting]);

  const saveContact = (c) => { writeContact(c); setContact(c); setSettingUp(false); setNumber(false); };
  const call = async () => {
    if (!onPhone) { setNumber((v) => !v); return; }
    try { await openUrl(`tel:${dialable(contact.phone)}`); } catch (_) { setNumber(true); }
  };
  const send = () => { const text = (input || '').trim(); if (text && !isLoading) onSend(text); };

  if (view === 'talk') {
    return (
      <div className="elder elder-talk">
        <div className="elder-top">
          <button type="button" className="elder-btn elder-btn-home" onClick={() => setView('home')}>‹ Home</button>
        </div>
        {ring}
        <div className="elder-thread" aria-label="Conversation">
          {messages.length === 0 && <p className="elder-hint">Ask a question or say what is on your mind. Type it below, or press the microphone and speak.</p>}
          {messages.map((msg) => (
            <ChatMessage
              key={msg.id}
              message={msg}
              metadata={msg.role === 'assistant' ? msg.metadata : null}
              onExecuteWebSearch={onExecuteWebSearch}
              sessionId={sessionId}
              userId={userId}
              onStop={msg.isStreaming && isLoading && !waiting ? onStop : undefined}
              elder
            />
          ))}
          {waiting && (
            <div className="elder-waiting" role="status">
              <span>{waiting}</span>
              <button type="button" className="elder-btn" onClick={onStop}>Stop</button>
            </div>
          )}
          <div ref={endRef} />
        </div>
        <div className="elder-ask">
          <textarea
            ref={inputRef}
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(); } }}
            placeholder="Type here"
            aria-label="Your message"
            rows={2}
          />
          <div className="elder-ask-buttons">
            <VoiceButton ref={voiceButtonRef} onTranscript={onTranscript} onLive={onLive} disabled={isLoading} style={{ width: '84px', height: '64px', minWidth: '84px', minHeight: '64px' }} />
            <button type="button" className="elder-btn elder-btn-go" disabled={isLoading || !(input || '').trim()} onClick={send}>Send</button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="elder elder-home">
      {ring}
      <h1>{userName ? `Hello, ${userName}.` : 'Hello.'}</h1>
      <div className="elder-buttons">
        <button type="button" className="elder-btn elder-btn-big elder-btn-go" onClick={() => setView('talk')}>Talk to Zynkbot</button>
        <button type="button" className="elder-btn elder-btn-big" onClick={onReminders}>Reminders</button>
        <button type="button" className="elder-btn elder-btn-big" onClick={onGrocery}>Grocery list</button>
        {contact && <button type="button" className="elder-btn elder-btn-big elder-btn-call" onClick={call}>Call {contact.name}</button>}
        {contact && number && <p className="elder-number" role="status">{contact.name}: {contact.phone}</p>}
        <button type="button" className="elder-btn elder-btn-big elder-btn-quiet" onClick={onEverything}>Everything else</button>
      </div>
      {heyZynkOn && (
        <div className="elder-card">
          <p>This phone listens all day for the two words &ldquo;Hey Zynk&rdquo;. Until it hears them, nothing it hears leaves the phone. What you ask after them is answered like a question you typed.</p>
          <button type="button" className="elder-btn" onClick={onHeyZynkOff}>Stop listening for &ldquo;Hey Zynk&rdquo;</button>
        </div>
      )}
      {settingUp
        ? <ContactForm contact={contact} onSave={saveContact} onCancel={() => setSettingUp(false)} />
        : <button type="button" className="elder-link" onClick={() => setSettingUp(true)}>{contact ? 'Change the person to call' : 'Add a person to call'}</button>}
    </div>
  );
}
