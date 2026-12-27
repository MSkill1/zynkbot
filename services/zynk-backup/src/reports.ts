// A problem report, sent from the app's Report window when the person presses Send.
//
// It is passed on by email to the one address in REPORT_TO and kept nowhere here: not
// in the database, not in the storage, and never in a log line. The address a person
// may give for an answer goes into the email's reply-to and nowhere else.
//
// The Report window has one box, "This is a security problem". Checked, the app sends
// `security: true`, and the email is titled as a security report so it is read first.
// The title is one of two fixed sentences: no word of the report is ever in it.

import { allow, callerKey, normalEmail } from "./accounts";
import type { Deps, Env } from "./types";
import { HttpError, intVar, json, readJson } from "./util";

const HOUR = 3600;
const DAY = 86_400;

/** A report is a few hundred log lines. Anything far beyond that is not a report. */
export const MAX_REPORT_CHARS = 300_000;

const closed = () => new HttpError(503, "reports_closed", "Reports cannot be received just now. Save the report as a file and send it yourself.");

export async function receiveReport(request: Request, env: Env, deps: Deps, now: number): Promise<Response> {
	if (!env.REPORT_TO) throw closed();
	if (!(await allow(env, `report-ip:${await callerKey(env, request)}`, 5, HOUR, now))) {
		throw new HttpError(429, "slow_down", "Too many reports from here in one hour. Save this one as a file and send it yourself.");
	}
	// Room for the report, the address and the JSON around them (a quote or a line
	// break in the report takes two bytes on the way).
	const body = await readJson(request, MAX_REPORT_CHARS * 2 + 4096);
	const report = typeof body.report === "string" ? body.report : "";
	if (report.trim().length < 20) throw new HttpError(400, "no_report", "There is no report to send.");
	if (report.length > MAX_REPORT_CHARS) throw new HttpError(413, "too_large", "The report is too large to send. Save it as a file instead.");
	let replyTo: string | undefined;
	if (typeof body.contact === "string" && body.contact.trim() !== "") {
		const e = normalEmail(body.contact);
		if (!e) throw new HttpError(400, "bad_email", "That does not look like an email address. Correct it, or leave the box empty.");
		replyTo = e;
	}
	// Only the app's own `true` counts: anything else is an ordinary report.
	const security = body.security === true;
	// A stop for the whole service, should someone use it to fill the mailbox.
	if (!(await allow(env, "reports-all", intVar(env.MAX_REPORTS_PER_DAY, 200), DAY, now))) {
		console.error("the day's limit on problem reports was reached");
		throw closed();
	}
	const lead = (security ? "The sender marked this as a security problem.\n" : "")
		+ (replyTo ? "The sender gave an address for an answer: use Reply.\n\n" : "The sender gave no address, so this cannot be answered.\n\n");
	const subject = security ? "A Zynkbot security report" : "A Zynkbot problem report";
	try {
		await deps.sendEmail(env, { to: env.REPORT_TO, subject, text: lead + report, ...(replyTo ? { replyTo } : {}) });
	} catch (e) {
		// The status only, as everywhere: never the report, never an address.
		console.error("a problem report could not be passed on:", String((e as Error)?.message ?? e).slice(0, 80));
		throw new HttpError(502, "not_sent", "The report could not be passed on just now. Save it as a file and send it yourself.");
	}
	return json({ ok: true });
}
