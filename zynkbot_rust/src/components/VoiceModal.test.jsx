// The Voice page's "How It Works" list says what "Hey Zynk" does with the phone's own
// model (KI-166, Matt, 2026-12-09), and says it only when that model is the one chosen.
import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { replyVoice } from '../utils/replyVoice';
import VoiceModal from './VoiceModal';

jest.mock('@tauri-apps/api/core', () => ({ invoke: jest.fn(() => Promise.resolve(null)) }));

const page = (props = {}) => render(
  <VoiceModal isOpen onClose={() => {}} voiceInputSource="vosk" onVoiceSourceChange={() => {}} heyZynkEnabled={false} onHeyZynkChange={() => {}}
    fruitlessTone={false} onFruitlessToneChange={() => {}} wakeWordModelReady ttsEnabled={false} onTtsEnabledChange={() => {}}
    keepScreenAwake={false} onKeepScreenAwakeChange={() => {}} {...props} />
);

describe('the Voice page and the phone\'s own model', () => {
  beforeEach(() => { window.WakeWordBridge = { startOnBoot: () => true, setStartOnBoot: () => {}, enrollStatus: () => '{}' }; });
  afterEach(() => { delete window.WakeWordBridge; });

  test('with the phone\'s own model the list says a question or a request is answered and nothing else', () => {
    page({ ownModel: true });
    const note = screen.getByTestId('own-model-note');
    expect(note.textContent).toContain('answers a question or a request, and stays silent for anything else');
    expect(note.textContent).toContain('open Zynkbot and use the microphone button');
  });

  test('with a cloud model the list does not say it', () => {
    page({ ownModel: false });
    expect(screen.queryByTestId('own-model-note')).toBeNull();
    expect(screen.getByText(/again after each response to continue the conversation/)).toBeTruthy();
  });
});

describe('the voice for reading aloud', () => {
  beforeEach(() => { localStorage.removeItem('zynkbot_tts_voice'); window.WakeWordBridge = { startOnBoot: () => true, setStartOnBoot: () => {}, enrollStatus: () => '{}' }; });
  afterEach(() => { delete window.WakeWordBridge; });

  test('the choice is kept, and "Hear it" speaks a sentence in it', () => {
    const heard = jest.fn();
    page({ onHearVoice: heard });
    const list = screen.getByLabelText('Voice for reading aloud');
    expect(list.value).toBe('alloy');
    fireEvent.change(list, { target: { value: 'nova' } });
    expect(list.value).toBe('nova');
    expect(replyVoice()).toBe('nova');
    fireEvent.click(screen.getByText('Hear it'));
    expect(heard).toHaveBeenCalledTimes(1);
    expect(heard.mock.calls[0][0]).toMatch(/This is how I sound/);
  });

  test('a name the service does not have falls back to the first voice', () => {
    localStorage.setItem('zynkbot_tts_voice', 'ballad');
    expect(replyVoice()).toBe('alloy');
  });
});

describe('the Voice page in HIPAA mode (Matt, 2026-12-21)', () => {
  beforeEach(() => { localStorage.removeItem('zynkbot_containment_mode'); window.WakeWordBridge = { startOnBoot: () => true, setStartOnBoot: () => {}, enrollStatus: () => '{}' }; });
  afterEach(() => { localStorage.removeItem('zynkbot_containment_mode'); delete window.WakeWordBridge; });

  test('a line under Dictation Engine says dictation stays on the device and replies are not read aloud', () => {
    localStorage.setItem('zynkbot_containment_mode', 'hipaa');
    page({ voiceInputSource: 'openai' });
    expect(screen.getByText(/HIPAA mode is on\. Dictation runs on this device whatever is chosen here, and replies are not read aloud in the app, because that uses OpenAI\./)).toBeTruthy();
  });

  test('in any other mode the line is not there', () => {
    localStorage.setItem('zynkbot_containment_mode', 'sovereign');
    page({ voiceInputSource: 'openai' });
    expect(screen.queryByText(/HIPAA mode is on/)).toBeNull();
  });
});
