// A copy built for the Google Play Store names no price (Matt, 2026-12-09; the Kits and
// Snap-ins pages and the Zynk Backup box since 2026-12-28). Three tour sentences name the
// price of Zynk Backup; that copy shows them without it. Every other copy shows the tours
// as they are written. The sentences without the price were put to Matt and approved on
// 2026-12-28.
import { useState, useEffect } from 'react';

export const PLAY_COPY_WORDS = {
  "A backup is optional, and it is paid: $3 a month. The Backup tour explains what it is and why it costs.":
    "A backup is optional, and it is paid. The Backup tour explains what it is and why it costs.",
  "Zynk Backup costs $3 a month, or $30 a year. That payment is how Zynkbot funds its further development.":
    "Zynk Backup is paid. That payment is how Zynkbot funds its further development.",
  "With Zynk Backup we store it for you, for $3 a month or $30 a year. Nothing to set up.":
    "With Zynk Backup we store it for you. Nothing to set up.",
};

/** A tour sentence as this copy shows it. */
export const forThisCopy = (text, sellsHere) => (sellsHere === false && PLAY_COPY_WORDS[text]) || text;

/** Whether this copy names prices: true until the app says otherwise. */
export function useSellsHere() {
  const [sells, setSells] = useState(true);
  useEffect(() => {
    let here = true;
    // Asked for at this moment, not at the top of the file, so that a screen which shows a
    // tour does not need the app to be there. Outside the app: as written.
    import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('zynk_backup_pay_here'))
      .then((v) => { if (here && v === false) setSells(false); })
      .catch(() => {});
    return () => { here = false; };
  }, []);
  return sells;
}
