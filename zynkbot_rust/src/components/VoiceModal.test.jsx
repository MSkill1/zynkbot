// The Voice page's "How It Works" list says what "Hey Zynk" does with the phone's own
// model (KI-166, Matt, 2026-12-09), and says it only when that model is the one chosen.
import React from 'react';
import { render, screen } from '@testing-library/react';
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
