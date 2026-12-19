// Sends are numbered as they begin, and Stop marks every send begun so far (2026-12-18).
// The same rule as src-tauri/src/stop.rs, on the page's side.
//
// Matt asked the phone's own model a question, pressed Stop while the model was still
// loading, and asked again. The first send settled three minutes later, and the page then
// treated the second one as finished: the waiting line went away, and no button came under
// the reply. A send stopped earlier must not touch the state of the one that followed it.
export function makeSendTurns() {
  let begun = 0;
  let stoppedThrough = 0;
  return {
    // A send begins: its number, counted from 1.
    begin() { begun += 1; return begun; },
    // The person pressed Stop: every send begun so far is stopped.
    stopAll() { stoppedThrough = begun; },
    // Was this send stopped?
    stopped(n) { return n <= stoppedThrough; },
    // Is this the newest send? Only the newest one ends the page's waiting state.
    newest(n) { return n === begun; },
  };
}
