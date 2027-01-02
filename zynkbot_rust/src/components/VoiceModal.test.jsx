// The Voice page's "How It Works" list says what "Hey Zynk" does with the phone's own
// model (KI-166, Matt, 2026-12-09), and says it only when that model is the one chosen.
import React from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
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

// Teaching the voice, on a phone newly set up (Matt, 2027-01-01). Three things he met:
// the row with Start was "underneath a wall of text that says how it works"; when the
// first twenty were not enough "it didn't pop up that it didn't work with the first 20,
// so it was not at all obvious"; and the page told him to move around and vary his voice,
// which lowered the very score the phone decides by (80 and 89 after twenty, 70 and 86
// after thirty, where 84.5 and 90 are needed; the page shows the first as 85).
describe('teaching the voice', () => {
  let status;
  beforeEach(() => {
    jest.useFakeTimers();
    status = { state: 'none', count: 0, needed: 20, enforcing: false, elsewhere: false, device: '', keep: -1, stop: -1, keepBar: 85, training: false };
    window.WakeWordBridge = { startOnBoot: () => true, setStartOnBoot: () => {}, enrollmentStatus: () => JSON.stringify(status), startEnrollment: jest.fn() };
  });
  afterEach(() => { delete window.WakeWordBridge; jest.useRealTimers(); });
  const tick = () => act(() => { jest.advanceTimersByTime(1600); });
  const before = (a, b) => !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
  const ASKS_TO_VARY = /facing away|across the room|louder and softer|in more ways/;

  test('the row with Start stands right under the switch, above "How It Works"', () => {
    page({ heyZynkEnabled: true });
    const start = screen.getByRole('button', { name: 'Start' });
    expect(before(screen.getByText('Enable wake word'), start)).toBe(true);
    expect(before(start, screen.getByText('Start listening when the phone starts'))).toBe(true);
    expect(before(start, screen.getByText('How It Works'))).toBe(true);
  });

  test('the window before teaching is short, asks for a normal voice, and its Start begins the count', () => {
    page({ heyZynkEnabled: true });
    fireEvent.click(screen.getByRole('button', { name: 'Start' }));
    const text = document.body.textContent;
    expect(text).toContain('Say "Hey Zynk" twenty times in your normal voice, facing the phone');
    expect(text).not.toMatch(ASKS_TO_VARY);
    expect(text).not.toContain('green Yes');
    const starts = screen.getAllByRole('button', { name: 'Start' });
    fireEvent.click(starts[starts.length - 1]);
    expect(window.WakeWordBridge.startEnrollment).toHaveBeenCalledTimes(1);
  });

  test('while the twenty are counted the page does not ask the person to move around', () => {
    status = { ...status, state: 'active', count: 3 };
    page({ heyZynkEnabled: true });
    const text = document.body.textContent;
    expect(text).toContain('Say it in your normal voice, facing the phone');
    expect(text).toContain('"Hey Zynk" only counts: it does not answer');
    expect(text).not.toMatch(ASKS_TO_VARY);
    expect(screen.queryByRole('button', { name: 'Start' })).toBeNull();
  });

  test('a round that was not enough opens a window that says so, once', () => {
    status = { ...status, state: 'active', count: 19 };
    page({ heyZynkEnabled: true });
    expect(screen.queryByTestId('teach-more')).toBeNull();
    status = { ...status, count: 20, needed: 30, keep: 80 };
    tick();
    const w = screen.getByTestId('teach-more');
    expect(screen.getByText('Not finished yet')).toBeTruthy();
    expect(w.textContent).toContain('it knows you 80% of the time and needs 85');
    expect(w.textContent).toContain('Your 20 are kept');
    expect(w.textContent).toContain('ten more times, in your normal voice, facing the phone');
    expect(w.textContent).toContain('Until then "Hey Zynk" does not answer');
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    expect(screen.queryByTestId('teach-more')).toBeNull();
    // It does not come back by itself while the ten are said.
    status = { ...status, count: 21 };
    tick();
    expect(screen.queryByTestId('teach-more')).toBeNull();
    // A second round that was not enough says so again.
    status = { ...status, count: 30, needed: 40, keep: 70 };
    tick();
    expect(screen.getByTestId('teach-more').textContent).toContain('Your 30 are kept');
  });

  test('when the other mark was the one missed, the window names no percent', () => {
    status = { ...status, state: 'active', count: 19 };
    page({ heyZynkEnabled: true });
    status = { ...status, count: 20, needed: 30, keep: 86 };
    tick();
    const w = screen.getByTestId('teach-more');
    expect(w.textContent).not.toContain('%');
    expect(w.textContent).toContain('cannot tell your voice from other sounds well enough yet');
  });

  test('opening the page in the middle of the extra ten shows the count and the short line, and no window', () => {
    status = { ...status, state: 'active', count: 24, needed: 30, keep: 67 };
    page({ heyZynkEnabled: true });
    tick();
    expect(screen.queryByTestId('teach-more')).toBeNull();
    const text = document.body.textContent;
    expect(text).toContain('Not finished yet: it knows your voice 67% of the time and needs 85. Your 20 are kept.');
    expect(text).not.toMatch(ASKS_TO_VARY);
  });

  // Start over (Matt, 2027-01-02: "Make the 3 small fixes"). A teaching could only be begun
  // again once it had ended. The Pixel sat at 30 of 40 with a set that kept failing the
  // test, and the only way on was ten more tries on top of the same set.
  test('while the count runs a Start over button opens the window that says the tries are cleared, and its Start begins again', () => {
    status = { ...status, state: 'active', count: 30, needed: 40, keep: 70 };
    page({ heyZynkEnabled: true });
    tick();
    fireEvent.click(screen.getByRole('button', { name: 'Start over' }));
    expect(document.body.textContent).toContain('Starting over clears the voice clips already on this phone.');
    expect(window.WakeWordBridge.startEnrollment).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Start' }));
    expect(window.WakeWordBridge.startEnrollment).toHaveBeenCalledTimes(1);
  });

  test('Cancel in that window keeps the tries', () => {
    status = { ...status, state: 'active', count: 7 };
    page({ heyZynkEnabled: true });
    fireEvent.click(screen.getByRole('button', { name: 'Start over' }));
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(window.WakeWordBridge.startEnrollment).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Start over' })).toBeTruthy();
  });

  test('Start over is not offered while the phone checks a round, before a teaching, or after one', () => {
    status = { ...status, state: 'active', count: 20, training: true };
    const { unmount } = page({ heyZynkEnabled: true });
    expect(screen.queryByRole('button', { name: 'Start over' })).toBeNull();
    unmount();
    status = { ...status, state: 'none', count: 0, training: false };
    const view = page({ heyZynkEnabled: true });
    expect(screen.queryByRole('button', { name: 'Start over' })).toBeNull();
    view.unmount();
    status = { ...status, state: 'done', count: 20, enforcing: true };
    page({ heyZynkEnabled: true });
    expect(screen.queryByRole('button', { name: 'Start over' })).toBeNull();
  });

  test('once the voice is taught the row says Done in one short line and offers Teach again', () => {
    status = { ...status, state: 'done', count: 20, enforcing: true };
    page({ heyZynkEnabled: true });
    expect(document.body.textContent).toContain('Done. A "Hey Zynk" that does not sound like you is ignored.');
    expect(screen.getByRole('button', { name: 'Teach again' })).toBeTruthy();
  });
});

