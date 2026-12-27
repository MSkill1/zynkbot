// A text file too long for the model to read in one message (KI-159, 2026-12-09).
//
// Until 2026-12-09 the app asked "Send anyway?" here. Yes sent the file, and the reply then
// failed or ignored the end of it; No left the page waiting for a reply that never came,
// with the typed words gone. Matt: "You can get rid of the send anyway message ... There
// should be an error if a file is too long." So the message is refused before anything is
// sent or cleared, and this is the sentence shown.
//
// The cap is the model's window, not a character count (Matt, 2026-10-25): roughly four
// characters to a token, and a quarter of the window (at least 2,000 tokens) kept for the
// conversation and the reply. The sizes are said in words, about six characters each.

const CHARS_PER_TOKEN = 4;
const CHARS_PER_WORD = 6;

/** The attached text files as the block that would be sent. */
export function textBlockOf(textFiles) {
  return (textFiles || []).map(f => `[Attached file: ${f.name}]\n\`\`\`\n${f.content}\n\`\`\``).join('\n\n');
}

/** How many tokens of file text fit beside the conversation and the reply. */
export function roomTokens(windowTokens) {
  return windowTokens - Math.max(2000, Math.floor(windowTokens / 4));
}

/** "about 1,400", "about 12,000": two figures are all the estimate is worth. */
function about(n) {
  const step = n < 10000 ? 100 : 1000;
  return (Math.max(step, Math.round(n / step) * step)).toLocaleString('en-US');
}

/**
 * The sentence to show when the attached text files are more than the model can read in one
 * message, or null when they fit. `attached` is the page's list (pictures are left out).
 */
export function tooLongNotice(attached, windowTokens, modelName) {
  const textFiles = (attached || []).filter(f => !f.isImage);
  if (textFiles.length === 0) return null;
  const chars = textBlockOf(textFiles).length;
  const room = roomTokens(windowTokens);
  if (Math.ceil(chars / CHARS_PER_TOKEN) <= room) return null;
  const name = (modelName || 'this model').replace(/\.gguf$/i, '');
  const one = textFiles.length === 1;
  return `${one ? 'This file is' : 'These files are'} too long to send: about ${about(chars / CHARS_PER_WORD)} words, and ${name} can read about ${about(room * CHARS_PER_TOKEN / CHARS_PER_WORD)} in one message with room left to answer.\n\n` +
    `Nothing was sent. Your message and the ${one ? 'file are' : 'files are'} still here.\n\n` +
    `For something this long, add it to the Knowledge Base instead: it is indexed there and searched when you ask. A model that reads more at once will also do.`;
}
