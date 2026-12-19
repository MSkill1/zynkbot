// Wording for "Export a sealed copy" and "Check a sealed copy" in Conversation History
// (Matt, 2026-12-09). What a seal shows is stated as it is and no further: the text has not
// changed since the seal was made, and which device's key made it. The time in a seal is the
// sealing device's own clock, and the page says so.

export const SEAL_EXPLAINED =
  'A sealed copy is a file with the text of this conversation and a seal. The seal shows if anything in the file is changed later, and which device made it. It does not prove the date to anyone else. For that, send the file to someone the same day. It is made only when you press this, and Zynkbot sends it nowhere: it goes only where you send it.';

// On a phone, after sealing: two things to do with the file (Matt, 2026-12-18: the share sheet
// on his phone had apps to send to and no folder to save in, and the note promised both).
export const SEALED_ON_PHONE = '✓ Sealed. Save it on this phone, or send it.';
export const SAVE_ON_PHONE = 'Save on this phone';
export const SEND_IT = 'Send it';
/** After the phone's own Save screen: the name the file got there. */
export function savedOnPhoneLine(name) {
  return name ? `✓ Saved on this phone as ${name}.` : '✓ Saved on this phone.';
}

function when(iso) {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return String(iso || '');
  return d.toLocaleString([], { dateStyle: 'long', timeStyle: 'short' });
}

/** What a check found, in sentences a person can read aloud. */
export function checkLine(v) {
  if (!v) return '';
  if (v.ok) {
    const n = v.messages === 1 ? '1 message' : `${v.messages} messages`;
    const who = v.by_this_device
      ? 'This device sealed it.'
      : `Another device sealed it. Its key begins ${String(v.signer || '').slice(0, 8)}.`;
    return `✓ Nothing in it has changed since it was sealed. Sealed ${when(v.sealed_at)} by the sealing device's clock. ${n}. ${who}`;
  }
  if (v.kind === 'changed') return '✗ The text was changed after it was sealed. This copy is not what was sealed.';
  if (v.kind === 'signature') return '✗ The seal itself was changed, or another key made it. Do not rely on this copy.';
  return `✗ This copy cannot be checked: ${v.reason || 'it is not a seal Zynkbot knows'}.`;
}

/** After an export on a computer: where the file is. */
export function savedLine(made) {
  return `✓ Saved as ${made.file_name}${made.folder ? ` in ${made.folder}` : ''}.`;
}
