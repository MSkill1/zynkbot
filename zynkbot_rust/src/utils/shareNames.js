// The names people see for the folders devices show each other (Matt, 2026-12-09).
//
// Until then the app, the guides and the tester notes said "share folder". Two testers read
// that as one folder that both of them share, when it is a folder each device shows the
// other, and it took fifteen minutes to straighten out. So the folder is named for where
// its files come from: this device, or the device by its name.

/** This device's own folder. */
export const OWN_FILES = 'Files from this device';

/** Said beside OWN_FILES on a phone, where a file saved from a linked device lands in it. */
export const OWN_FILES_NOTE = 'files you download go here too';

/** The Zynkbot folder a phone makes for itself; a desktop's folders have names of the person's choosing. */
const DEFAULT_FOLDER = 'ZynkbotShare';

/** Another device's folder: "Files from Dad's phone". */
export function filesFrom(deviceName) {
  const name = String(deviceName || '').trim();
  return `Files from ${name || 'another device'}`;
}

/**
 * The title of the file list: where the files come from, and the folder's own name when the
 * person gave it one ("Files from this device: Recipes").
 */
export function fileListTitle(from, folderName) {
  const folder = String(folderName || '').trim();
  return folder && folder !== DEFAULT_FOLDER ? `${from}: ${folder}` : from;
}
