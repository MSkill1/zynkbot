// A picture can be sent by itself (Matt, 2026-12-23: "sometimes you want to do as a response
// or to add information, like a screenshot you forgot to attach"). Until then Send did
// nothing, and said nothing, when a picture was attached and the box was empty.
//
// Only pictures: a document with no words is still not sent. And not in Child Mode, which
// checks the words of a message before anything is answered.

// True when there is nothing typed and what is attached is pictures and nothing else.
// `resentImages` are the pictures a message sent again brings with it (Regenerate, a retry).
export function pictureAlone(text, attachedFiles, resentImages, containmentMode) {
  if ((text || '').trim()) return false;
  if ((containmentMode || '').toLowerCase() === 'child') return false;
  const files = Array.isArray(attachedFiles) ? attachedFiles : [];
  if (files.length > 0) return files.every((f) => f && f.isImage);
  return Array.isArray(resentImages) && resentImages.length > 0;
}

// The text of the person's turn once the model's one-line record of the picture is known.
// A picture sent alone is its record and nothing else: no empty first line.
export function withPictureRecord(content, note) {
  const text = typeof content === 'string' ? content : '';
  return text.trim() ? `${text}\n[Picture: ${note}]` : `[Picture: ${note}]`;
}

// What goes out when a sent message is sent again (Regenerate, or edited and saved). A
// picture that was sent by itself holds only the app's own record line as its text, and that
// line must not go back to the model as if the person had typed it: such a message goes out
// as a picture alone again. A message with words of the person's own goes out as it stands.
export function textToSendAgain(content, images) {
  const text = typeof content === 'string' ? content : '';
  if (!Array.isArray(images) || images.length === 0) return text;
  return text.replace(/\n?\[Picture:[^\]]*\]\s*/g, '').trim() ? text : '';
}
