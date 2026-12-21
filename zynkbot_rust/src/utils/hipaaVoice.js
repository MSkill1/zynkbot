// HIPAA mode and the voice (Matt, 2026-12-21: "Disable voice through OpenAI in HIPAA mode.
// Use the local model."). In that mode dictation runs on the engine on the device whatever
// the Voice page's choice is, and no reply is sent to OpenAI to be read aloud. The mode is
// read from the copy App.jsx keeps in the browser store (zynkbot_containment_mode), which
// is written before anything can be said or read. The dictation commands in Rust refuse on
// their own as well (commands/safety.rs, OPENAI_VOICE_OFF).

/** Whether the mode is HIPAA. */
export const hipaaOn = () => {
  try { return (localStorage.getItem('zynkbot_containment_mode') || '').toLowerCase() === 'hipaa'; } catch (_) { return false; }
};

/** The Voice page's choice: 'vosk' (on the device) or 'openai'. */
export const chosenDictation = () => {
  try { return localStorage.getItem('zynkbot_voice_input_source') || 'vosk'; } catch (_) { return 'vosk'; }
};

/** The engine dictation runs on now: the choice, except in HIPAA mode. */
export const dictationInUse = () => (hipaaOn() ? 'vosk' : chosenDictation());

/** Tells the phone's own code which engine to dictate with; it cannot read the browser store. */
export const tellThePhone = () => {
  try { window.AndroidPaths?.setVoiceInputSource?.(dictationInUse()); } catch (_) {}
};
