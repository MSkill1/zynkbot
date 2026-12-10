// The voice of "Read aloud" and of spoken replies to typed messages (Matt, 2026-12-10:
// "go ahead and add the voice picker"). These are the names OpenAI's tts-1 accepted on
// 2026-12-10; "ballad" and "verse" were refused by it. Hands-free replies do not come
// through here: they use the phone's own voice.
export const REPLY_VOICES = ['alloy', 'ash', 'coral', 'echo', 'fable', 'nova', 'onyx', 'sage', 'shimmer'];
export const DEFAULT_REPLY_VOICE = 'alloy';
const KEY = 'zynkbot_tts_voice';

export function replyVoice() {
  try {
    const v = localStorage.getItem(KEY);
    return REPLY_VOICES.includes(v) ? v : DEFAULT_REPLY_VOICE;
  } catch (_) {
    return DEFAULT_REPLY_VOICE;
  }
}

export function setReplyVoice(v) {
  if (!REPLY_VOICES.includes(v)) return replyVoice();
  try { localStorage.setItem(KEY, v); } catch (_) {}
  return v;
}

/** "nova" -> "Nova", for the list. */
export function voiceLabel(v) {
  return v.charAt(0).toUpperCase() + v.slice(1);
}
