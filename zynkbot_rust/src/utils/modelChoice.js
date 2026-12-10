// The model the person chose on this device is saved as its file path. When that file is
// no longer in the list at start (removed, moved, a drive not there), another model on the
// device may take its place, and a cloud model never does by itself (KI-176, 2026-12-10).
// Before this the app went on to the first cloud model with a key and said nothing.

const isLocal = (m) => (m.type || m.model_type) === 'local';

/**
 * null: the saved choice is not a model file, or the file is still listed.
 * 'another': the file is gone and another model on the device is listed.
 * 'none': the file is gone and no model on the device is listed.
 */
export function goneDeviceModel(stored, models) {
  if (!stored || !stored.toLowerCase().endsWith('.gguf')) return null;
  if (models.some((m) => m.id === stored)) return null;
  return models.some(isLocal) ? 'another' : 'none';
}

export const DEVICE_MODEL_GONE = 'The model on this device that you chose was not found. Nothing is sent to a cloud model in its place. Choose a model under System Controls, Current Model.';

let told = false;
/** True the first time in a run of the app, so the notice is shown once. */
export function tellOnceThatItIsGone() {
  if (told) return false;
  told = true;
  return true;
}
