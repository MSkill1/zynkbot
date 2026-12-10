// What "Report a problem" carries of the conversation when its box is ticked: the last ten
// exchanges, not the whole thread (Matt, 2026-12-09: "I didn't realize how long that report
// was"; a day's thread had gone into one report whole). An exchange is a message of the
// person's with everything said in answer to it.

export const REPORT_EXCHANGES = 10;

const line = (m) => `${m.role === 'user' ? 'You' : 'Zynkbot'}: ${typeof m.content === 'string' ? m.content : ''}`;

/** The last `n` exchanges of `messages` as text, with a first line saying what was left out. */
export function lastExchanges(messages, n = REPORT_EXCHANGES) {
  const list = Array.isArray(messages) ? messages : [];
  const asked = [];
  list.forEach((m, i) => { if (m && m.role === 'user') asked.push(i); });
  const from = asked.length > n ? asked[asked.length - n] : 0;
  const kept = list.slice(from).filter(Boolean);
  const body = kept.map(line).join('\n\n');
  if (from === 0) return body;
  return `[The last ${n} exchanges of ${asked.length}. The earlier ones are left out.]\n\n${body}`;
}

/** `zynkbot-report-2026-12-09-1954.txt`, by the device's own clock. */
export function reportFileName(now = new Date()) {
  const p = (x) => String(x).padStart(2, '0');
  return `zynkbot-report-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}-${p(now.getHours())}${p(now.getMinutes())}.txt`;
}
