// Sending the sign-in code. One provider for now; the rest of the service only
// knows `sendEmail`.

import type { Email, Env } from "./types";

export async function sendEmail(env: Env, fetcher: (input: string, init?: RequestInit) => Promise<Response>, msg: Email): Promise<void> {
	if (!env.EMAIL_API_KEY) throw new Error("email is not set up");
	if (env.EMAIL_PROVIDER === "resend") {
		const r = await fetcher(`${env.EMAIL_API_BASE || "https://api.resend.com"}/emails`, {
			method: "POST",
			headers: { authorization: `Bearer ${env.EMAIL_API_KEY}`, "content-type": "application/json" },
			body: JSON.stringify({ from: env.EMAIL_FROM, to: [msg.to], subject: msg.subject, text: msg.text, ...(msg.replyTo ? { reply_to: msg.replyTo } : {}) }),
		});
		// The status only: a provider's error text can repeat the address.
		if (!r.ok) throw new Error(`email refused with status ${r.status}`);
		return;
	}
	throw new Error("no email provider is chosen");
}

export function codeEmail(to: string, code: string): Email {
	const spaced = `${code.slice(0, 4)} ${code.slice(4)}`;
	return {
		to,
		subject: "Your Zynk Backup code",
		text:
			`Your code for Zynk Backup is ${spaced}\n\n` +
			// The same email serves the app and the website's page, so it names neither as the
			// only place (2026-12-09: it said "Type it into Zynkbot" to a person on the page).
			"Type it in where you asked for it: in Zynkbot, or on the Zynk Backup page. It works for ten minutes, and only once. " +
			"If you asked more than once, only the newest code works.\n\n" +
			"If you did not ask for a code, you can ignore this message. Nobody can sign in without it.\n",
	};
}
