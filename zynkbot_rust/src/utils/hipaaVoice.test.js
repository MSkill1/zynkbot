// HIPAA mode and the voice (Matt, 2026-12-21: "Disable voice through OpenAI in HIPAA mode.
// Use the local model."): which engine dictation runs on, and what the phone is told.
import { hipaaOn, chosenDictation, dictationInUse, tellThePhone } from './hipaaVoice';

beforeEach(() => { localStorage.clear(); });
afterEach(() => { delete window.AndroidPaths; });

test('nothing saved: not HIPAA mode, and dictation on the device', () => {
  expect(hipaaOn()).toBe(false);
  expect(chosenDictation()).toBe('vosk');
  expect(dictationInUse()).toBe('vosk');
});

test('OpenAI chosen on the Voice page is used in every mode but HIPAA, and the choice is kept', () => {
  localStorage.setItem('zynkbot_voice_input_source', 'openai');
  for (const mode of ['sovereign', 'guardian', 'child']) {
    localStorage.setItem('zynkbot_containment_mode', mode);
    expect(hipaaOn()).toBe(false);
    expect(dictationInUse()).toBe('openai');
  }
  for (const mode of ['hipaa', 'HIPAA']) {
    localStorage.setItem('zynkbot_containment_mode', mode);
    expect(hipaaOn()).toBe(true);
    expect(dictationInUse()).toBe('vosk');
    expect(chosenDictation()).toBe('openai');
  }
  // Back out of HIPAA mode the choice is in use again.
  localStorage.setItem('zynkbot_containment_mode', 'sovereign');
  expect(dictationInUse()).toBe('openai');
});

test('the phone is told the engine in use, not the choice', () => {
  const told = [];
  window.AndroidPaths = { setVoiceInputSource: (v) => told.push(v) };
  localStorage.setItem('zynkbot_voice_input_source', 'openai');
  tellThePhone();
  localStorage.setItem('zynkbot_containment_mode', 'hipaa');
  tellThePhone();
  localStorage.setItem('zynkbot_containment_mode', 'sovereign');
  tellThePhone();
  expect(told).toEqual(['openai', 'vosk', 'openai']);
});

test('on a computer there is no phone to tell, and nothing breaks', () => {
  expect(() => tellThePhone()).not.toThrow();
});
