import React, { useState, useEffect, useRef } from 'react';
import Icon from './Icon';
import ControlsPage from './ControlsPage';
import { openUrl } from '@tauri-apps/plugin-opener';

// Offline Vosk dictation ships for Android, Linux desktop and Windows desktop.
// macOS is still excluded: libvosk.dylib is not bundled, so the offline option is
// disabled there and OpenAI Whisper is shown/used instead. The matching runtime
// routing lives in useVoiceInput.js (isDesktopLinux / isDesktopWindows) — keep the
// two in step, or the UI will refuse an option the backend actually supports.
// navigator.platform reports "Win32" on 64-bit Windows too.
const voskAvailable =
  !!window.VoskBridge ||
  navigator.platform.toLowerCase().includes('linux') ||
  navigator.platform.toLowerCase().includes('win');

const sectionHeadingStyle = {
  color: '#8be9fd',
  fontSize: '0.85rem',
  fontWeight: '600',
  textTransform: 'uppercase',
  letterSpacing: '0.05em',
  margin: '16px 0 8px',
};

const rowStyle = {
  display: 'flex',
  justifyContent: 'space-between',
  alignItems: 'center',
  padding: '10px 0',
  borderBottom: '1px solid #44475a',
};

const labelStyle = {
  color: '#f8f8f2',
  fontSize: '0.9rem',
};

const mutedStyle = {
  color: '#6272a4',
  fontSize: '0.78rem',
  marginTop: '3px',
};

// Pill-shaped toggle switch rendered as a styled checkbox wrapper.
// Matches the checkbox-in-label pattern used in CollapsibleSidebar.
function Toggle({ checked, onChange, id }) {
  return (
    <label
      htmlFor={id}
      style={{
        position: 'relative',
        display: 'inline-block',
        width: '44px',
        height: '24px',
        cursor: 'pointer',
        flexShrink: 0,
      }}
    >
      <input
        id={id}
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        style={{ opacity: 0, width: 0, height: 0, position: 'absolute' }}
      />
      <span
        style={{
          position: 'absolute',
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          background: checked ? '#8be9fd' : '#44475a',
          borderRadius: '24px',
          transition: 'background 0.2s',
        }}
      />
      <span
        style={{
          position: 'absolute',
          top: '3px',
          left: checked ? '23px' : '3px',
          width: '18px',
          height: '18px',
          background: checked ? '#282a36' : '#6272a4',
          borderRadius: '50%',
          transition: 'left 0.2s, background 0.2s',
        }}
      />
    </label>
  );
}

// The Voice Commands page (rewritten 2026-12-07, Matt: "We have now expanded voice commands
// and how you use Zynkbot for all of the kits and everything far beyond what it was. We need
// to come up with a detailed explanation"). Plain words, one phrase per row; the kit groups
// say they apply only when that kit is on. Keep it in step with docs/ANDROID_USER_GUIDE.md.
const COMMAND_SECTIONS = [
  {
    title: 'Two ways to talk',
    intro: 'Everything below works both ways: spoken after "Hey Zynk", or dictated with the mic button under the message box. Typing it works too.',
    items: [
      { cmd: '"Hey Zynk"', desc: 'Say it, wait for the chime, then ask. One question per wake: Zynkbot answers, then goes back to waiting for "Hey Zynk". It never listens on its own. If nothing is said within six seconds it closes with a short tone.' },
      { cmd: 'The mic button', desc: 'Tap it, talk, and the words appear in the message box. It stops by itself after a minute of silence, so a pause to think does not cut you off. Tap Send, or Enter.' },
      { cmd: 'Tap the Z', desc: 'Woke it by accident? Tapping the green Z cancels listening, or stops a reply being read, without sending anything.' },
      { cmd: '"Stop"', desc: 'Typed or dictated in the app, it stops a spoken reply. Hands-free the microphone is off while Zynkbot speaks, so tap the Z or the Stop button instead.' },
      { cmd: 'Numbers', desc: 'Say them as words or digits: "ten minutes", "10 minutes", "2 Powerade zero", "half a cup".' },
    ],
  },
  {
    title: 'Done by the app itself, instantly',
    intro: 'These never go to a model. They are the same every time and work offline.',
    items: [
      { cmd: '"Set a timer for 10 minutes"', desc: 'Zynkbot\'s own timer: it rings and says what it is with the phone asleep or the app closed. Seconds, minutes or hours; as many as you like. "Stop timer" cancels; with several, say "cancel the 10 minute timer". "Check timer" says what is left.' },
      { cmd: '"Set an alarm for 7:30 AM"', desc: '"Wake me up at 7 15" and "alarm at 6" work too. Without AM or PM it is the next one to come. "Cancel alarm", "cancel the 7 30 alarm", "check alarms".' },
      { cmd: '"Start stopwatch"', desc: '"Stop stopwatch" keeps the time, "start stopwatch" continues it, "reset stopwatch" clears it, "check stopwatch" says it.' },
      { cmd: 'When it rings', desc: 'Tap the orange Stop above the message box, or Stop on the notification. "Hey Zynk" cannot be heard over the ring. Left alone it stops after 30 seconds.' },
      { cmd: '"Remember: the gate code is 4471"', desc: 'The word remember, a colon, then the fact: saved in exactly those words, no rewording. Dictation often hears the colon as "colin" or "cohen"; those are accepted.' },
      { cmd: '"What\'s the weather tomorrow?"', desc: 'Answered from Open-Meteo, no model and no key. Name a place ("weather in Boston") or it uses the town you have told it you live in.' },
      { cmd: '"Save that as a document called Outreach plan"', desc: 'The last reply becomes a file in the Zynkbot folder. "Make a list of three launch sites and save it as a document called sites" does both in one go.' },
    ],
  },
  {
    title: 'Your to-do list',
    intro: 'On from the first day. The plain forms are done by the app with no model call.',
    items: [
      { cmd: '"Remind me to renew my passport"', desc: 'Goes on the list at once. "Add call the dentist to my to-do list" and "don\'t let me forget to call the dentist" do the same.' },
      { cmd: '"Remind me to walk at 1 pm"', desc: 'A task with a time rings at that time, like an alarm, with a Stop button, over the lock screen too, on every device you have paired. "Tomorrow at 9", "on Friday at noon" and "in 20 minutes" work. A day with no clock time sets no reminder.' },
      { cmd: '"Call my mechanic at 3, can you set an alarm?"', desc: 'A task asked for as an alarm or timer is the same thing: the task goes on the list and the reminder is set. "I need to call the vet at 4 pm, set me an alarm" too.' },
      { cmd: '"I called the dentist"', desc: 'Ticks the task off. "Take renew my passport off the list" removes it; "put it back" undoes that.' },
      { cmd: '"What\'s on my to-do list?"', desc: 'Read back by the app from the list itself, in the fewest words.' },
      { cmd: 'Things to buy', desc: '"Remind me to buy bread" goes on the Grocery list, not the to-do list, when that kit is on.' },
    ],
  },
  {
    title: 'Grocery kit',
    intro: 'When the Grocery kit is on. The list is grouped by the part of the store, and it is the same on every device you have paired.',
    items: [
      { cmd: '"We\'re out of milk"', desc: 'Milk goes on the list. "Add bananas and dish soap", "we need coffee", "pick up eggs" do the same. Zynkbot answers with one line: "Added milk to your grocery list."' },
      { cmd: '"Add 2 Powerade zero"', desc: 'Say the number with the item and the list shows "Powerade zero ×2". "A dozen eggs" and "2 pounds of chicken" keep the amount in words.' },
      { cmd: '"Got the eggs"', desc: 'Ticks eggs off. "Take bread off the list" removes it, and Zynkbot says what it took off; "put bread back" undoes it.' },
      { cmd: '"What\'s on my grocery list?"', desc: 'Reads it back. "What do I usually buy?" and "when did I last buy coffee?" are answered from the list\'s history.' },
      { cmd: '"I had milk with breakfast"', desc: 'Changes nothing. Only being out of something, needing it, or having bought it touches the list.' },
    ],
  },
  {
    title: 'Kitchen kit',
    intro: 'When the Kitchen kit is on. It knows what is in your kitchen from the tick lists you gave it and from what you bought lately.',
    items: [
      { cmd: '"What can I make tonight?"', desc: 'One or two dishes from what you have, within how you eat, with what is missing named. With the Grocery kit on, the missing things go straight onto the list.' },
      { cmd: '"We\'re out of eggs"', desc: 'Takes eggs out of the kitchen and puts them on the Grocery list. If the freezer held them, they come off the freezer too.' },
      { cmd: '"Add marinara to my kitchen"', desc: 'Goes on the kitchen\'s own lists, not the Grocery list. "I have brisket in the fridge" and "put cumin in the spice rack" the same.' },
      { cmd: '"Put six pounds of hamburger in the freezer"', desc: 'The freezer list counts: hamburger (1 lb) ×6. "I took a chili out of the freezer" counts one down, "I froze the rest of the chili" moves the leftovers in with their count, and "no more chili in the freezer" clears it.' },
      { cmd: '"Plan my week"', desc: 'One dinner for each of the next seven days, your liked dishes first, then new ones from what you have. The plan appears in the Kitchen window under This week. "What\'s for dinner tonight?" is answered from it.' },
      { cmd: '"I\'m making chili again"', desc: 'Zynkbot tells you the note you left the last time: "less paprika". After you cook, tap Made it in the Kitchen window, and next time it asks how it went.' },
      { cmd: '"Make that keto" / "for two"', desc: 'Give it a recipe and ask for it changed: keto, vegetarian, fewer people.' },
    ],
  },
  {
    title: 'Diet snap-in',
    intro: 'When the Diet snap-in is on. The model names the foods; the app does the arithmetic from the food table inside it.',
    items: [
      { cmd: '"I had two eggs and a cup of hash browns for breakfast"', desc: 'Each food is logged with its amount, and the reply gives the day so far against your goals. Without an amount a usual serving is counted.' },
      { cmd: '"I didn\'t have the hash browns after all"', desc: 'Removes the entry. "Actually it was half a cup" changes the amount. "Take the toast off my food log" works too.' },
      { cmd: '"My son ate three hot dogs"', desc: 'Someone else\'s food is not logged.' },
      { cmd: '"What have I eaten today?"', desc: 'The day so far. Zynkbot never comments on your weight.' },
    ],
  },
  {
    title: 'Scanner kit',
    intro: 'When the Scanner kit is on. The camera is a tap, not a voice command.',
    items: [
      { cmd: 'Scan a package', desc: 'Tap Scan under the message box, point the phone at the barcode, and the product is shown. "Add to the Grocery list" puts it on the list. On a computer, type the number under the barcode.' },
    ],
  },
  {
    title: 'How Zynkbot decides who answers',
    intro: '',
    items: [
      { cmd: 'The app first', desc: 'Timers, alarms, the weather, "Remember:", the plain to-do forms and a saved document are read by the app and never reach a model.' },
      { cmd: 'Then the kits', desc: 'Every other message goes to the model, with only the kits it could be for: a message about food goes with the Diet and Kitchen kits, one about a task with the To-do kit. Name the thing when it could be either, "grocery list" or "to-do list".' },
      { cmd: 'A question changes nothing', desc: '"What\'s on my list?" reads it; it never adds. Taking something off is always said back, so a wrong removal is heard and can be undone.' },
      { cmd: 'If it ignores you', desc: 'A kit that misses a message that was plainly for it: tell us the exact words. The one place it is decided is the kit\'s own file, and it is fixed there for everyone.' },
    ],
  },
];

function VoiceCommandsModal({ onClose }) {
  // Each group folds (Matt, 2026-12-07: "that list is going to grow quickly"). The first two
  // start open; a kit's group opens on a tap.
  const [open, setOpen] = useState({ [COMMAND_SECTIONS[0].title]: true, [COMMAND_SECTIONS[1].title]: true });
  const toggle = (t) => setOpen((o) => ({ ...o, [t]: !o[t] }));
  return (
    <ControlsPage icon="📋" title="Voice Commands" accent="#8be9fd" zIndex={2500} closeLabel="Close" onClose={onClose}
      intro={<>What you can say, and what happens to it. Everything here works spoken after "Hey Zynk", dictated with the mic button, or typed. Tap a group to open it.</>}>
      {COMMAND_SECTIONS.map((section) => (
        <div key={section.title} style={{ marginBottom: '6px' }}>
          <button type="button" aria-expanded={!!open[section.title]} onClick={() => toggle(section.title)}
            style={{ display: 'flex', alignItems: 'center', gap: '8px', width: '100%', background: '#343746', border: 'none', borderRadius: '8px', padding: '12px 10px', marginTop: '8px', cursor: 'pointer', textAlign: 'left' }}>
            <span aria-hidden="true" style={{ color: '#8be9fd', width: '14px', flexShrink: 0 }}>{open[section.title] ? '▾' : '▸'}</span>
            <span style={{ ...sectionHeadingStyle, margin: 0 }}>{section.title}</span>
            <span style={{ color: '#6272a4', fontSize: '0.78rem', marginLeft: 'auto' }}>{section.items.length}</span>
          </button>
          {open[section.title] && section.intro && <div style={{ color: '#9aa5c4', fontSize: '0.82rem', margin: '8px 0 10px' }}>{section.intro}</div>}
          {open[section.title] && section.items.map(({ cmd, desc }) => (
            <div key={cmd} style={{ marginBottom: '12px' }}>
              <div style={{
                fontFamily: 'monospace',
                fontSize: '0.88rem',
                color: '#50fa7b',
                background: '#1e1f29',
                border: '1px solid #44475a',
                borderRadius: '5px',
                padding: '5px 10px',
                display: 'inline-block',
                marginBottom: '3px',
              }}>
                {cmd}
              </div>
              <div style={{ color: '#9aa5c4', fontSize: '0.82rem', paddingLeft: '2px' }}>{desc}</div>
            </div>
          ))}
        </div>
      ))}
    </ControlsPage>
  );
}

export default function VoiceModal({
  isOpen,
  onClose,
  voiceInputSource,
  onVoiceSourceChange,
  heyZynkEnabled,
  onHeyZynkChange,
  fruitlessTone,
  onFruitlessToneChange,
  wakeWordModelReady,
  wakeState = '',
  wakeWordDownloadProgress,
  wakeWordDownloadError,
  onDownloadModels,
  ttsEnabled,
  onTtsEnabledChange,
  keepScreenAwake,
  onKeepScreenAwakeChange,
}) {
  const [showCommands, setShowCommands] = useState(false);
  const [exactAllowed, setExactAllowed] = useState(true);
  const [startOnBoot, setStartOnBoot] = useState(() => { try { return window.WakeWordBridge?.startOnBoot ? !!window.WakeWordBridge.startOnBoot() : true; } catch (_) { return true; } });
  useEffect(() => {
    if (!isOpen) return;
    try { if (window.VoiceCommandBridge?.canScheduleExact) setExactAllowed(!!window.VoiceCommandBridge.canScheduleExact()); } catch (_) {}
  }, [isOpen]);

  // Voice enrollment card (Android): the wake service's status, re-read while the
  // modal is open so the count moves as the clips come in.
  const [enroll, setEnroll] = useState(null);
  const readEnroll = () => {
    try {
      const raw = window.WakeWordBridge?.enrollmentStatus?.();
      if (raw) setEnroll(JSON.parse(raw));
    } catch (_) {}
  };
  useEffect(() => {
    if (!isOpen || !window.WakeWordBridge?.enrollmentStatus) return;
    readEnroll();
    const t = setInterval(readEnroll, 1500);
    return () => clearInterval(t);
  }, [isOpen]);
  const enrollCall = (fn) => () => { try { fn(); } catch (_) {} readEnroll(); };
  // The explanation shown before teaching starts: 'start' (first time) or 'again'.
  const [teachInfo, setTeachInfo] = useState(null);
  // Switching the wake word on with no voice on file opens that explanation at once
  // (2026-11-03): until the phone is taught, "Hey Zynk" answers nothing, so the switch
  // alone would look broken.
  const wasEnabled = useRef(heyZynkEnabled);
  useEffect(() => {
    const turnedOn = heyZynkEnabled && !wasEnabled.current;
    wasEnabled.current = heyZynkEnabled;
    if (turnedOn && enroll && !enroll.enforcing && enroll.state !== 'active') setTeachInfo('start');
  }, [heyZynkEnabled, enroll]);

  if (!isOpen) return null;

  const effectiveSource = voskAvailable ? (voiceInputSource || 'vosk') : 'openai';

  return (
    <>
      {/* The shared page shell (ui-redo, 2026-11-18). */}
      <ControlsPage
        icon="🎤"
        title="Voice"
        accent="#8be9fd"
        zIndex={2000}
        closeLabel="Close"
        onClose={onClose}
        introKey="voice"
        intro={<>Dictation types what you say into the message box. "Hey Zynk" asks a question hands-free: one question per wake, and it never listens on its own. Spoken replies read the answers aloud. <b>Try this:</b> turn on Hey Zynk and wait a few seconds for the microphone to turn green and shrink to a dot. Then say it, wait for the tone, and ask something short. If it does not answer and a "Was that you?" card appears, tap Yes: Zynkbot listens, and learns your voice from that try. Tap No if it was not you.</>}
      >

        {/* Hey Zynk first: the switch people open this screen for was below the fold,
            behind the close button (Matt, 2026-09-20). */}
        {/* Hey Zynk — only shown on Android (window.WakeWordBridge present) */}
        {!!window.WakeWordBridge && (
          <>
            <p style={sectionHeadingStyle}>Hey Zynk — Wake Word Detection</p>
            <div style={rowStyle}>
              <span style={labelStyle}>Enable wake word</span>
              <Toggle
                id="hey-zynk-toggle"
                checked={heyZynkEnabled}
                onChange={onHeyZynkChange}
              />
            </div>

            {/* Status line: the models take a few seconds to load after the switch; people
                said "Hey Zynk" at once and thought it was broken (Matt, 2026-10-25). */}
            {heyZynkEnabled && (() => {
              const s = wakeState;
              const line = s === 'listening' ? ['#50fa7b', '● Listening for "Hey Zynk".']
                : (s === 'dictating' || s === 'turn') ? ['#50fa7b', '● Hearing you.']
                : s === 'paused' ? ['#ffb86c', 'Paused: another app is using the microphone.']
                : ['#ffb86c', '⏳ Starting up. Give it a few seconds: the microphone turns green, then shrinks to a dot. Then say "Hey Zynk".'];
              return <p style={{ color: line[0], fontSize: '0.82rem', lineHeight: 1.45, margin: '6px 0 0 0' }}>{line[1]}</p>;
            })()}

            {/* After a restart (2026-10-25): the assistant service tries to bring the
                listener back at boot; if Android refuses, a notification offers a tap. */}
            {!!window.WakeWordBridge?.startOnBoot && (
              <div style={rowStyle}>
                <div>
                  <div style={labelStyle}>Start listening when the phone starts</div>
                  <div style={mutedStyle}>If Hey Zynk was on, it comes back after a restart. If the phone does not allow it, a notification offers a tap instead.</div>
                </div>
                <Toggle
                  id="start-on-boot-toggle"
                  checked={startOnBoot}
                  onChange={(val) => { setStartOnBoot(val); try { window.WakeWordBridge.setStartOnBoot(!!val); } catch (_) {} }}
                />
              </div>
            )}

            {/* How it works, right under the switch (Matt, 2026-10-25). */}
              <div style={{
                background: '#1e1f29',
                border: '1px solid #44475a',
                borderRadius: '8px',
                padding: '12px 14px',
                marginTop: '12px',
                marginBottom: '4px',
              }}>
                <p style={{ ...sectionHeadingStyle, margin: '0 0 8px 0' }}>How It Works</p>
                <ol style={{ margin: 0, paddingLeft: '18px', color: '#9aa5c4', fontSize: '0.84rem', lineHeight: '1.6' }}>
                  <li>Say <span style={{ color: '#50fa7b', fontFamily: 'monospace' }}>"Hey Zynk"</span> and wait for the tone before speaking.</li>
                  <li>Speak your question or command.</li>
                  <li>Stop talking. After 1.5 seconds of silence you'll hear a second tone confirming your message was sent.</li>
                  <li>Say <span style={{ color: '#50fa7b', fontFamily: 'monospace' }}>"Hey Zynk"</span> again after each response to continue the conversation.</li>
                  <li>If it does not answer and the screen is on, a <span style={{ color: '#50fa7b' }}>"Was that you?"</span> card appears for ten seconds with a green Yes and a red No. Tap Yes if it was you: Zynkbot listens, and that try is added to what it knows of your voice. Tap No if it was not, and it learns that too. This is how it gets better at hearing you, and the better it gets, the less the card appears. Once it knows your voice it asks only when it is in doubt; while it is new to you it asks more freely, and stays quiet for ten minutes after a No or a card you left alone.</li>
                </ol>
              </div>

            <div style={rowStyle}>
              <span style={labelStyle}>Play a tone when a trigger hears nothing</span>
              <Toggle
                id="fruitless-tone-toggle"
                checked={!!fruitlessTone}
                onChange={onFruitlessToneChange}
              />
            </div>
            <p style={{ color: '#9aa5c4', fontSize: '0.8rem', lineHeight: 1.45, margin: '4px 0 0 0' }}>
              If "Hey Zynk" fires but hears nothing, nothing is sent. With this on, a second
              tone tells you it closed; with it off, you only hear the first chime.
            </p>

            {/* Teach Zynkbot your voice (2026-10-22): Start, then say "Hey Zynk" 20 times;
                each one is saved as a real clip and only chimes, and only while this page
                is open (2026-11-03). The phone then trains its personal verifier from them
                and, if it tests well enough, enforces it; until a profile enforces, the
                wake word answers nothing (WakeWordService enrollment, WakeVerifierTrainer). */}
            {heyZynkEnabled && enroll && (() => {
              const s = enroll.state;
              const collecting = s === 'active';
              const done = enroll.enforcing;
              const needsAnother = s === 'done' && !enroll.enforcing;
              const btn = (label, onClick, primary) => (
                <button onClick={onClick} style={{
                  padding: '8px 14px', borderRadius: '6px', border: '1px solid #6272a4', whiteSpace: 'nowrap',
                  background: primary ? '#50fa7b' : '#44475a', color: primary ? '#282a36' : '#f8f8f2', cursor: 'pointer',
                }}>{label}</button>
              );
              return (
                <div style={{ ...rowStyle, alignItems: 'center', gap: '12px' }}>
                  <div style={{ flex: 1 }}>
                    <span style={labelStyle}>{collecting ? 'Say "Hey Zynk", wait for the count, say it again' : 'Teach Zynkbot your voice'}</span>
                    <div style={mutedStyle}>
                      {collecting
                        ? (enroll.training
                            ? 'Checking the ones you gave it…'
                            : enroll.needed > 20
                              ? `Not quite yet: on the first ${enroll.needed - 10} it knew your voice ${enroll.keep >= 0 ? enroll.keep + '% of the time' : 'too seldom'} and it needs ${enroll.keepBar}. The ${enroll.needed - 10} are kept; say it ten more times, in more ways: from across the room, facing away, quick and slow, louder and softer, with a breath between each. Watch the score.`
                              : 'Keep this page open; nothing counts while it is closed. TV off. Move around: facing the phone, facing away, from across the room. Vary how you say it: quick and slow, louder and softer, the way it comes out when you mean it, with a breath between each. From the tenth one the score below says how well it knows you; it needs ' + enroll.keepBar + '. Until the twenty are in, "Hey Zynk" only counts; it does not answer.')
                        : enroll.elsewhere
                          ? (enroll.device && enroll.device !== 'unknown'
                              ? `The voice profile here was taught on another phone (${enroll.device}), and that phone's microphone sounds different, so "Hey Zynk" is ignored on this one. Tap Teach again, then say it twenty times.`
                              : 'The voice profile here is from before each phone kept its own, so it may have been taught on another microphone. "Hey Zynk" is ignored on this phone until you teach it. Tap Teach again, then say it twenty times, about two minutes.')
                        : done
                          ? 'Done. A "Hey Zynk" that does not sound like you is ignored. When it misses you and the screen is on, a "Was that you?" card appears: tap Yes each time it was you and it learns the ways of saying it that it missed; tap No when it was not. The better it knows you, the less often the card appears.'
                          : needsAnother
                            ? 'Those twenty were not clear enough to tell you from other sounds, so "Hey Zynk" stays off. Tap Teach again and say it somewhere quieter, slower, and in more ways.'
                            : 'Until you do, "Hey Zynk" is ignored. Say it twenty times so it learns to tell you from the TV. Take your time; the count is kept. Each phone learns your voice through its own microphone, so teach each one once.'}
                    </div>
                  </div>
                  {collecting && (
                    <div style={{ textAlign: 'center', minWidth: '72px' }}>
                      <div style={{ fontSize: '1.6rem', fontWeight: 'bold', lineHeight: 1, color: '#f8f8f2' }}>{enroll.count}</div>
                      <div style={{ fontSize: '0.7rem', color: '#9aa5c4' }}>of {enroll.needed}</div>
                      {/* The running score (2026-12-05): the held-out estimate on the clips so far, from the tenth on. */}
                      {enroll.keep >= 0 && (
                        <div style={{ fontSize: '0.75rem', marginTop: '6px', color: enroll.keep >= enroll.keepBar ? '#50fa7b' : '#ffb86c' }}>
                          knows you {enroll.keep}%<div style={{ fontSize: '0.65rem', color: '#9aa5c4' }}>needs {enroll.keepBar}</div>
                        </div>
                      )}
                    </div>
                  )}
                  {!collecting && btn(done || needsAnother ? 'Teach again' : 'Start', () => setTeachInfo(done || needsAnother ? 'again' : 'start'), !done)}
                </div>
              );
            })()}

            {/* What teaching does, before it starts. Shown over the settings; Start begins
                counting (and, for "again", clears the clips already on the phone). */}
            {teachInfo && (
              <ControlsPage icon="🎤" title="Teach Zynkbot your voice" accent="#8be9fd" size="small" zIndex={2500} closeLabel="Close" onClose={() => setTeachInfo(null)}>
                  <div style={{ color: '#f8f8f2', fontSize: '0.88rem', lineHeight: 1.5 }}>
                    <p style={{ margin: '0 0 10px 0' }}>
                      Zynkbot needs to know your voice before "Hey Zynk" will answer, so that a
                      television or someone else cannot set it off.
                    </p>
                    <p style={{ margin: '0 0 10px 0' }}>
                      Say "Hey Zynk" twenty times, with the TV off and this page open. Wait for the count
                      to move between each one, and move around: facing the phone, facing away, from
                      across the room. Vary how you say it too: quick and slow, louder and softer, as it
                      comes out when you mean it. Nothing counts while this page is closed, so take your time.
                    </p>
                    <p style={{ margin: '0 0 10px 0' }}>
                      From the tenth one a score shows how well it knows you. When the twenty are in, Zynkbot
                      builds a profile of your voice; if the score is not high enough yet it keeps the twenty
                      and asks for ten more rather than starting over. Each phone is taught separately, because
                      every microphone sounds a little different.
                    </p>
                    <p style={{ margin: '0 0 10px 0' }}>
                      The twenty are a start. Afterwards, when "Hey Zynk" does not answer you and the screen
                      is on, a "Was that you?" card appears in the middle of the screen for ten seconds, with
                      a green Yes and a red No. Tap Yes and Zynkbot listens, and adds that try to what it
                      knows of your voice. Tap No if it was the television or someone else, and it learns
                      that as well. Those taps are what make it better. Expect the card often in the first
                      days and less and less after that: once it knows you, it asks only when it is in doubt.
                      After a No, or a card you leave alone, a new profile stays quiet for ten minutes.
                    </p>
                    {teachInfo === 'again' && (
                      <p style={{ margin: '0 0 10px 0', color: '#ffb86c' }}>Starting over clears the voice clips already on this phone.</p>
                    )}
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'flex-end', gap: '10px', marginTop: '14px' }}>
                    <button onClick={() => setTeachInfo(null)} style={{
                      padding: '8px 14px', borderRadius: '6px', border: '1px solid #6272a4', background: '#44475a', color: '#f8f8f2', cursor: 'pointer',
                    }}>Cancel</button>
                    <button onClick={() => { setTeachInfo(null); enrollCall(() => window.WakeWordBridge.startEnrollment())(); }} style={{
                      padding: '8px 14px', borderRadius: '6px', border: '1px solid #6272a4', background: '#50fa7b', color: '#282a36', cursor: 'pointer',
                    }}>Start</button>
                  </div>
              </ControlsPage>
            )}

            {heyZynkEnabled && !wakeWordModelReady && (
              <div style={{
                padding: '12px',
                background: '#1e1f29',
                borderRadius: '8px',
                border: '1px solid #8be9fd',
                marginTop: '8px',
              }}>
                <p style={{ color: '#8be9fd', fontSize: '0.85rem', margin: '0 0 8px 0', fontWeight: 'bold' }}>
                  Voice models needed
                </p>
                {wakeWordDownloadProgress > 0 ? (
                  <div>
                    <div style={{ background: '#44475a', borderRadius: '4px', height: '8px', overflow: 'hidden' }}>
                      <div style={{
                        background: '#8be9fd',
                        height: '100%',
                        width: `${wakeWordDownloadProgress}%`,
                        transition: 'width 0.3s ease',
                      }} />
                    </div>
                    <p style={{ color: '#9aa5c4', fontSize: '0.8rem', margin: '6px 0 0' }}>
                      Downloading… {wakeWordDownloadProgress}%
                    </p>
                  </div>
                ) : (
                  <>
                    {wakeWordDownloadError && (
                      <p style={{ color: '#ff5555', fontSize: '0.8rem', margin: '0 0 6px 0' }}>
                        {wakeWordDownloadError}
                      </p>
                    )}
                    <button
                      onClick={onDownloadModels}
                      style={{
                        padding: '6px 14px',
                        background: '#8be9fd',
                        color: '#282a36',
                        border: 'none',
                        borderRadius: '4px',
                        fontSize: '0.85rem',
                        fontWeight: 'bold',
                        cursor: 'pointer',
                      }}
                    >
                      Download (~3 MB)
                    </button>
                  </>
                )}
              </div>
            )}

            {heyZynkEnabled && wakeWordModelReady && (
              <p style={{ color: '#50fa7b', fontSize: '0.82rem', margin: '6px 0 0' }}>
                Models ready ✓
              </p>
            )}
          </>
        )}

        {/* Dictation */}
        <p style={{ ...sectionHeadingStyle, marginTop: '12px' }}>Dictation Engine</p>

        <div
          style={{
            padding: '10px',
            background: effectiveSource === 'vosk' ? '#1e1f29' : 'transparent',
            borderRadius: '6px',
            border: effectiveSource === 'vosk' ? '1px solid #44475a' : '1px solid transparent',
            marginBottom: '6px',
            cursor: voskAvailable ? 'pointer' : 'default',
            opacity: voskAvailable ? 1 : 0.5,
          }}
          onClick={() => voskAvailable && onVoiceSourceChange('vosk')}
        >
          <label style={{ display: 'flex', alignItems: 'center', gap: '10px', cursor: voskAvailable ? 'pointer' : 'default' }}>
            <input
              type="radio"
              name="voiceSource"
              value="vosk"
              checked={effectiveSource === 'vosk'}
              disabled={!voskAvailable}
              onChange={() => onVoiceSourceChange('vosk')}
              style={{ accentColor: '#8be9fd', cursor: voskAvailable ? 'pointer' : 'default' }}
            />
            <div>
              <div style={{ ...labelStyle, fontWeight: '500' }}>
                Offline — Vosk
                {!voskAvailable && <span style={{ color: '#6272a4', fontWeight: '400' }}> (not available on macOS)</span>}
              </div>
              <div style={mutedStyle}>Runs on device. No internet needed. Produces no punctuation; large language models do not need punctuation to understand a request.</div>
            </div>
          </label>
        </div>

        <div
          style={{
            padding: '10px',
            background: effectiveSource === 'openai' ? '#1e1f29' : 'transparent',
            borderRadius: '6px',
            border: effectiveSource === 'openai' ? '1px solid #44475a' : '1px solid transparent',
            cursor: 'pointer',
          }}
          onClick={() => onVoiceSourceChange('openai')}
        >
          <label style={{ display: 'flex', alignItems: 'center', gap: '10px', cursor: 'pointer' }}>
            <input
              type="radio"
              name="voiceSource"
              value="openai"
              checked={effectiveSource === 'openai'}
              onChange={() => onVoiceSourceChange('openai')}
              style={{ accentColor: '#8be9fd', cursor: 'pointer' }}
            />
            <div>
              <div style={{ ...labelStyle, fontWeight: '500' }}>OpenAI Whisper</div>
              <div style={mutedStyle}>Cloud transcription with punctuation. Requires OPENAI_API_KEY. Audio is sent to OpenAI; its API policy says it is not used for training and the transcription service keeps no audio for abuse monitoring (policy read 2026-10-25).</div>
              <button
                onClick={(e) => { e.preventDefault(); openUrl('https://developers.openai.com/api/docs/guides/your-data'); }}
                style={{ marginTop: '6px', padding: '5px 10px', borderRadius: '6px', border: '1px solid #6272a4', background: 'rgba(98,114,164,0.2)', color: '#8be9fd', fontSize: '0.8rem', cursor: 'pointer' }}
              >Read OpenAI's data retention policy</button>
            </div>
          </label>
        </div>

        {/* Voice Response */}
        <p style={sectionHeadingStyle}>Voice Response</p>
        <div style={rowStyle}>
          <div>
            <div style={labelStyle}>Speak replies in the app</div>
            <div style={mutedStyle}>
              Hands-free "Hey Zynk" replies are always spoken, whether the screen is on
              or off and whether the app is open or not. Turn this on to also hear replies
              to messages you type or dictate in the app.
              {ttsEnabled && ' Uses OpenAI TTS (alloy) — requires OPENAI_API_KEY. Say "stop" or use the Stop button to interrupt.'}
            </div>
          </div>
          <Toggle
            id="tts-toggle"
            checked={ttsEnabled}
            onChange={onTtsEnabledChange}
          />
        </div>


        {/* Web Search: the "Auto-execute in voice sessions" toggle was removed
            2026-09-20 — hands-free always searches now, unconditionally (GitHub
            #26: there was never a way to answer "want me to search?" by voice).
            An "always search, skip the confirmation" setting for typed chat is a
            different, unbuilt feature — see the roadmap. */}

        {/* Screen */}
        <p style={sectionHeadingStyle}>Screen</p>
        <div style={{ ...rowStyle, borderBottom: 'none' }}>
          <div>
            <div style={labelStyle}>Keep screen awake</div>
            <div style={mutedStyle}>Stops the display sleeping while Zynkbot is open. Does not affect listening.</div>
          </div>
          <Toggle
            id="keep-screen-awake-toggle"
            checked={keepScreenAwake}
            onChange={onKeepScreenAwakeChange}
          />
        </div>

        {/* Zynkbot's own timers and alarms need the "Alarms & reminders" switch on
            Android 12+ (denied by default on 14+); without it the clock app takes them. */}
        {!!window.VoiceCommandBridge?.canScheduleExact && !exactAllowed && (
          <div style={{ ...rowStyle, alignItems: 'center', gap: '12px' }}>
            <div style={{ flex: 1 }}>
              <div style={labelStyle}>Let Zynkbot run its own timers and alarms</div>
              <div style={mutedStyle}>Android needs your permission for an app to ring at an exact time. Until then timers and alarms go to the clock app, which cannot ring from the lock screen or say how long is left.</div>
            </div>
            <button onClick={() => { try { window.VoiceCommandBridge.openExactAlarmSettings(); } catch (_) {} }}
              style={{ padding: '8px 14px', borderRadius: '6px', border: 'none', background: '#50fa7b', color: '#282a36', cursor: 'pointer', whiteSpace: 'nowrap', fontWeight: 600 }}>
              Allow
            </button>
          </div>
        )}

        {/* Voice Commands reference */}
        <div style={{ marginTop: '20px', paddingTop: '14px', borderTop: '1px solid #44475a', textAlign: 'center' }}>
          <button
            onClick={() => setShowCommands(true)}
            style={{
              padding: '8px 18px',
              background: 'rgba(98,114,164,0.2)',
              color: '#8be9fd',
              border: '1px solid #6272a4',
              borderRadius: '6px',
              fontSize: '0.85rem',
              fontWeight: '600',
              cursor: 'pointer',
              width: '100%',
            }}
          >
            <Icon name="copy" /> View Voice Commands
          </button>
        </div>

      </ControlsPage>

      {showCommands && <VoiceCommandsModal onClose={() => setShowCommands(false)} />}
    </>
  );
}
