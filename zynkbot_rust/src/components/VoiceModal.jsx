import React, { useState, useEffect, useRef } from 'react';
import { REPLY_VOICES, replyVoice, setReplyVoice, voiceLabel } from '../utils/replyVoice';
import { hipaaOn } from '../utils/hipaaVoice';
import Icon from './Icon';
import ControlsPage from './ControlsPage';
import { VoiceCommandsModal } from './VoiceCommands';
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

export default function VoiceModal({
  isOpen,
  onClose,
  voiceInputSource,
  onVoiceSourceChange,
  heyZynkEnabled,
  onHeyZynkChange,
  fruitlessTone,
  onFruitlessToneChange,
  raiseReplyVolume,
  onRaiseReplyVolumeChange,
  wakeWordModelReady,
  wakeState = '',
  wakeWordDownloadProgress,
  wakeWordDownloadError,
  onDownloadModels,
  ttsEnabled,
  onTtsEnabledChange,
  onHearVoice,
  keepScreenAwake,
  onKeepScreenAwakeChange,
  ownModel = false,
}) {
  const [showCommands, setShowCommands] = useState(false);
  const [chosenVoice, setChosenVoice] = useState(replyVoice);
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
  // A round that was not enough says so in a window of its own (Matt, 2027-01-01: "it
  // didn't pop up that it didn't work with the first 20, so it was not at all obvious").
  // Until then only the small text under the row changed and the count read "20 of 30".
  // Shown at the moment the phone asks for ten more, which is while this page is open:
  // a teaching "Hey Zynk" counts only then.
  const [moreInfo, setMoreInfo] = useState(false);
  const lastNeeded = useRef(null);
  useEffect(() => {
    const n = enroll && enroll.state === 'active' ? enroll.needed : null;
    if (n != null && lastNeeded.current != null && n > lastNeeded.current) setMoreInfo(true);
    lastNeeded.current = n;
  }, [enroll]);

  if (!isOpen) return null;

  const effectiveSource = voskAvailable ? (voiceInputSource || 'vosk') : 'openai';

  return (
    <>
      {/* The shared page shell (ui-redo, 2026-11-18). */}
      <ControlsPage
        icon="🎤"
        title="Voice"
        tour={enroll && !enroll.enforcing ? 'voiceteach' : 'voice'}
        accent="#8be9fd"
        zIndex={2000}
        closeLabel="Close"
        onClose={onClose}
        introKey="voice"
        intro={<>Dictation types what you say into the message box. "Hey Zynk" asks a question hands-free: one question per wake, and it never listens on its own. Spoken replies read the answers aloud. <b>Try this:</b> {window.WakeWordBridge ? <>switch on "Enable wake word", then teach Zynkbot your voice: say "Hey Zynk" twenty times, about two minutes.</> : <>click the microphone by the message box, speak, and click it again.</>}</>}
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

            {/* The teaching row stands here, right under the switch (Matt, 2027-01-01: "when you
                haven't trained Zinc before ... the start button should be up at the top. Right now
                it's underneath a wall of text that says how it works"). It was below the list and
                the two sound switches. */}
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
                              ? `Not finished yet: ${enroll.keep >= 0 && enroll.keep < enroll.keepBar ? 'it knows your voice ' + enroll.keep + '% of the time and needs ' + enroll.keepBar : 'it cannot tell your voice from other sounds well enough'}. Your ${enroll.needed - 10} are kept. Say it ten more times, in your normal voice, facing the phone.`
                              : 'Keep this page open and the TV off. Say it in your normal voice, facing the phone, with a breath between each. Until the count is full, "Hey Zynk" only counts: it does not answer.')
                        : enroll.elsewhere
                          ? (enroll.device && enroll.device !== 'unknown'
                              ? `The voice profile here was taught on another phone (${enroll.device}), whose microphone sounds different, so "Hey Zynk" is ignored on this one. Tap Teach again.`
                              : 'The voice profile here may have been taught on another phone, so "Hey Zynk" is ignored on this one. Tap Teach again: twenty times, about two minutes.')
                        : done
                          ? 'Done. A "Hey Zynk" that does not sound like you is ignored. When it misses you, a "Was that you?" card appears: each Yes or No teaches it.'
                          : needsAnother
                            ? 'Those twenty were not clear enough to tell you from other sounds, so "Hey Zynk" stays off. Tap Teach again and say it somewhere quiet, in your normal voice.'
                            : 'Until you do, "Hey Zynk" is ignored. Say it twenty times, about two minutes, so it learns to tell you from the TV.'}
                    </div>
                    {/* Start over, while a teaching goes on (Matt, 2027-01-02: "Make the 3 small
                        fixes"). Until now a teaching could only be begun again once it had ended:
                        tries counted by mistake stayed in the set, and a phone whose set kept
                        failing the test had no way out. It opens the same window as Teach again,
                        which says that the tries so far are cleared. Not offered while the phone
                        is checking a round: that check would write its result over the new start. */}
                    {collecting && !enroll.training && (
                      <button data-testid="teach-start-over" onClick={() => setTeachInfo('again')} style={{
                        marginTop: '8px', padding: '6px 12px', borderRadius: '6px', border: '1px solid #6272a4',
                        background: '#44475a', color: '#f8f8f2', cursor: 'pointer', fontSize: '0.82rem',
                      }}>Start over</button>
                    )}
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
                  <li>Stop talking. After about 2 seconds of silence you'll hear a second tone confirming your message was sent.</li>
                  <li>Say <span style={{ color: '#50fa7b', fontFamily: 'monospace' }}>"Hey Zynk"</span> again after each response to continue the conversation.</li>
                  {/* KI-166 (Matt, 2026-12-09): with a model on the device the app answers a question
                      or a request and nothing else, and that has to be said where the switch is. */}
                  {ownModel && <li data-testid="own-model-note">You are using the phone's own model. With it, "Hey Zynk" answers a question or a request, and stays silent for anything else. To talk something over, open Zynkbot and use the microphone button.</li>}
                  <li>If it does not answer and the screen is on, a <span style={{ color: '#50fa7b' }}>"Was that you?"</span> card appears for ten seconds. Tap Yes if it was you, and Zynkbot listens. Tap No if it was not. Each tap teaches it your voice. While it is new to you, it stays quiet for ten minutes after a No or a card you left alone.</li>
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

            <div style={rowStyle}>
              <span style={labelStyle}>Raise the volume for spoken answers</span>
              <Toggle
                id="raise-reply-volume-toggle"
                checked={!!raiseReplyVolume}
                onChange={onRaiseReplyVolumeChange}
              />
            </div>
            <p style={{ color: '#9aa5c4', fontSize: '0.8rem', lineHeight: 1.45, margin: '4px 0 0 0' }}>
              If the media volume is below 70 percent when "Hey Zynk" answers, it goes up to
              70 percent while the answer is spoken and back down afterwards. A volume you
              change during the answer is kept. The chimes are not raised.
            </p>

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
                      Say "Hey Zynk" twenty times in your normal voice, facing the phone, with the TV off
                      and this page open. Wait for the count to move between each one.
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

            {/* Ten more are needed: said in a window (2027-01-01). The percent is given only
                when it is the one that was missed: the phone's test has a second mark, how
                many other sounds the profile stops, that this page does not show. */}
            {moreInfo && enroll && enroll.state === 'active' && (
              <ControlsPage icon="🎤" title="Not finished yet" accent="#ffb86c" size="small" zIndex={2500} closeLabel="Close" onClose={() => setMoreInfo(false)}>
                  <div data-testid="teach-more" style={{ color: '#f8f8f2', fontSize: '0.88rem', lineHeight: 1.5 }}>
                    <p style={{ margin: '0 0 10px 0' }}>
                      {enroll.keep >= 0 && enroll.keep < enroll.keepBar
                        ? `Zynkbot does not know your voice well enough yet: it knows you ${enroll.keep}% of the time and needs ${enroll.keepBar}.`
                        : 'Zynkbot cannot tell your voice from other sounds well enough yet.'}
                    </p>
                    <p style={{ margin: '0 0 10px 0' }}>
                      Your {enroll.needed - 10} are kept. Say "Hey Zynk" ten more times, in your normal voice, facing the phone.
                    </p>
                    <p style={{ margin: '0 0 10px 0' }}>Until then "Hey Zynk" does not answer.</p>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: '14px' }}>
                    <button onClick={() => setMoreInfo(false)} style={{
                      padding: '8px 14px', borderRadius: '6px', border: '1px solid #6272a4', background: '#50fa7b', color: '#282a36', cursor: 'pointer',
                    }}>OK</button>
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
        {/* HIPAA mode (Matt, 2026-12-21: "Disable voice through OpenAI in HIPAA mode. Use the
            local model."): the choice below is kept and not used while the mode is on. */}
        {hipaaOn() && (
          <p style={{ ...mutedStyle, color: '#f1fa8c', margin: '0 0 8px' }}>
            HIPAA mode is on. Dictation runs on this device whatever is chosen here, and replies are not read aloud in the app, because that uses OpenAI.
          </p>
        )}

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
              {ttsEnabled && ' Say "stop" or use the Stop button to interrupt.'}
            </div>
          </div>
          <Toggle
            id="tts-toggle"
            checked={ttsEnabled}
            onChange={onTtsEnabledChange}
          />
        </div>
        <div style={rowStyle}>
          <div>
            <label htmlFor="reply-voice" style={labelStyle}>Voice for reading aloud</label>
            <div style={mutedStyle}>
              The voice of the Read aloud button under a reply, and of replies spoken with
              the switch above. It is OpenAI's voice service: it needs your OpenAI key, and
              the text that is read goes to OpenAI. Hands-free replies use the phone's own voice.
            </div>
          </div>
          <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexShrink: 0, marginLeft: '12px' }}>
            <select
              className="dark-select"
              id="reply-voice"
              value={chosenVoice}
              onChange={(e) => setChosenVoice(setReplyVoice(e.target.value))}
              style={{ background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '6px 8px', fontSize: '0.85rem', colorScheme: 'dark' }}
            >
              {REPLY_VOICES.map((v) => <option key={v} value={v}>{voiceLabel(v)}</option>)}
            </select>
            {onHearVoice && (
              <button
                type="button"
                onClick={() => onHearVoice('This is how I sound when I read a reply to you.')}
                style={{ background: 'transparent', color: '#8be9fd', border: '1px solid #44475a', borderRadius: '6px', padding: '6px 10px', fontSize: '0.85rem', cursor: 'pointer' }}
              >
                Hear it
              </button>
            )}
          </div>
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
