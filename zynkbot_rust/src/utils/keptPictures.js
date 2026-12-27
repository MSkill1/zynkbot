// Pictures this device kept for a thread (thread_pictures.rs, 2026-12-09: the five threads
// last written to keep theirs) go back under the messages they were sent with whenever
// stored rows are put on the page: after a restart, from History, or when the thread on
// screen is replaced by its stored copy. `kept` is what the thread_pictures command gives:
// [{ message_id, images: [{ base64, mimeType }] }], where message_id is the stored row's
// id, the id rowToMessage gives a restored message. A message that already holds pictures
// (sent while the thread was open) keeps its own. Returns the same array when nothing
// changes, so the page does not draw again for nothing.
export function withKeptPictures(messages, kept) {
  if (!Array.isArray(messages) || !Array.isArray(kept) || kept.length === 0) return messages;
  const byId = new Map(kept.filter((k) => k && Array.isArray(k.images) && k.images.length > 0).map((k) => [k.message_id, k.images]));
  if (byId.size === 0) return messages;
  let changed = false;
  const out = messages.map((m) => {
    if (m.role !== 'user' || !byId.has(m.id) || (Array.isArray(m.images) && m.images.length > 0)) return m;
    changed = true;
    return { ...m, images: byId.get(m.id) };
  });
  return changed ? out : messages;
}
