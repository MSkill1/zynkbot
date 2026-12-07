// Which earlier pictures in a thread travel again with a new message (the page keeps them
// while the thread is open). The newest turn that had pictures travels whole, however many
// (KI-130, 2026-12-07: a message with four screenshots was never sent again, because the cap
// of three was applied turn by turn and a turn of four never fitted); earlier turns are added
// while the total stays within three. Nothing travels once more than two user turns have gone
// by without a picture, unless the new message brings one. The Rust side applies the same
// rule to what it is handed (chat.rs, carry_pictures).
export function picturesToCarry(recent, hasNewPictures) {
  let turnsSincePicture = 0;
  for (let i = recent.length - 1; i >= 0; i--) {
    if (recent[i].role !== 'user') continue;
    if (Array.isArray(recent[i].images) && recent[i].images.length > 0 && !recent[i].sendFailed) break;
    turnsSincePicture++;
  }
  const withPictures = new Set();
  if (!(hasNewPictures || turnsSincePicture <= 2)) return withPictures;
  let total = 0;
  let newestTaken = false;
  for (let i = recent.length - 1; i >= 0; i--) {
    const n = (recent[i].role === 'user' && Array.isArray(recent[i].images) && !recent[i].sendFailed) ? recent[i].images.length : 0;
    if (n === 0) continue;
    if (!newestTaken) { withPictures.add(i); total = n; newestTaken = true; continue; }
    if (total + n > 3) break;
    withPictures.add(i); total += n;
  }
  return withPictures;
}
