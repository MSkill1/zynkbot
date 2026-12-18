// The whole service on this machine, kept running, so the app can be tried against it:
// `wrangler dev` with a local database and local storage, and a stand-in for Stripe and
// for the email provider. Nothing leaves the machine.
//
// Usage: node scripts/local_service.mjs     (Ctrl-C stops it and clears its files)
//
// The service answers at http://127.0.0.1:8791. The stand-in, at http://127.0.0.1:8792,
// also answers what a trial needs and a real person would do by hand:
//   GET  /last-code   the sign-in code in the newest email, digits only
//   POST /paid        tells the service that the newest checkout was paid
//   POST /ended       tells the service that the subscription has ended
//
// The app's own trial against it (zynkbot_rust/src-tauri):
//   ZYNK_BACKUP_TRIAL=http://127.0.0.1:8791 ZYNK_BACKUP_TRIAL_AID=http://127.0.0.1:8792 \
//     cargo test --lib against_the_service_itself -- --ignored --nocapture

import { spawn, execFileSync } from "node:child_process";
import { createHmac } from "node:crypto";
import http from "node:http";
import { mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const here = path.dirname(path.dirname(new URL(import.meta.url).pathname));
const PORT = 8791;
const AID_PORT = 8792;
const WEBHOOK_SECRET = "whsec_local_service";
const state = mkdtempSync(path.join(os.tmpdir(), "zynk-backup-local-"));
const bin = path.join(here, "node_modules", ".bin", "wrangler");
const base = `http://127.0.0.1:${PORT}`;

const sessions = [];
const emails = [];
let status = "active";
let events = 0;

// A message from Stripe, signed the way Stripe signs.
async function tell(type, object) {
	const event = JSON.stringify({ id: `evt_local_${++events}`, type, data: { object } });
	const t = Math.floor(Date.now() / 1000);
	const sig = createHmac("sha256", WEBHOOK_SECRET).update(`${t}.${event}`).digest("hex");
	const r = await fetch(`${base}/v1/stripe/webhook`, { method: "POST", headers: { "content-type": "application/json", "stripe-signature": `t=${t},v1=${sig}` }, body: event });
	return r.status;
}

const subscription = () => ({
	id: "sub_local_1", customer: "cus_local_1", status, cancel_at_period_end: false,
	metadata: { account_id: sessions.at(-1)?.client_reference_id },
	items: { data: [{ price: { id: "price_month" }, current_period_end: Math.floor(Date.now() / 1000) + (status === "active" ? 30 : -1) * 86400 }] },
});

const aid = http.createServer((req, res) => {
	let body = "";
	req.on("data", (c) => (body += c));
	req.on("end", async () => {
		const send = (code, obj) => {
			res.writeHead(code, { "content-type": "application/json" });
			res.end(JSON.stringify(obj));
		};
		try {
			// What the service asks of the email provider and of Stripe.
			if (req.method === "POST" && req.url === "/emails") {
				emails.push(JSON.parse(body));
				return send(200, { id: "email_local" });
			}
			if (req.method === "POST" && req.url === "/v1/checkout/sessions") {
				sessions.push(Object.fromEntries(new URLSearchParams(body)));
				return send(200, { id: `cs_local_${sessions.length}`, url: `https://checkout.stripe.test/cs_local_${sessions.length}` });
			}
			if (req.method === "POST" && req.url === "/v1/billing_portal/sessions") {
				return send(200, { id: "bps_local_1", url: "https://billing.stripe.test/bps_local_1" });
			}
			if (req.method === "GET" && req.url === "/v1/subscriptions/sub_local_1") {
				return send(200, subscription());
			}
			// What a trial asks.
			if (req.method === "GET" && req.url === "/last-code") {
				const code = /(\d{4}) (\d{4})/.exec(emails.at(-1)?.text ?? "");
				return code ? send(200, { code: code[1] + code[2] }) : send(404, { error: "no email yet" });
			}
			if (req.method === "POST" && req.url === "/paid") {
				if (!sessions.length) return send(409, { error: "no checkout yet" });
				status = "active";
				const answered = await tell("checkout.session.completed", { mode: "subscription", subscription: "sub_local_1", customer: "cus_local_1", client_reference_id: sessions.at(-1).client_reference_id });
				return send(answered === 200 ? 200 : 502, { webhook: answered });
			}
			if (req.method === "POST" && req.url === "/ended") {
				status = "canceled";
				const answered = await tell("customer.subscription.deleted", subscription());
				return send(answered === 200 ? 200 : 502, { webhook: answered });
			}
			send(404, { error: { type: "unknown" } });
		} catch (e) {
			send(500, { error: String(e) });
		}
	});
});

let dev;
const stop = () => {
	dev?.kill("SIGTERM");
	aid.close();
	setTimeout(() => {
		rmSync(state, { recursive: true, force: true });
		process.exit(0);
	}, 800);
};
process.on("SIGINT", stop);
process.on("SIGTERM", stop);

await new Promise((r) => aid.listen(AID_PORT, "127.0.0.1", r));
const env = { ...process.env, CI: "true", WRANGLER_SEND_METRICS: "false" };
execFileSync(bin, ["d1", "migrations", "apply", "zynk-backup", "--local", "--persist-to", state], { cwd: here, env, stdio: "pipe" });
const vars = {
	STRIPE_API_BASE: `http://127.0.0.1:${AID_PORT}`, STRIPE_SECRET_KEY: "sk_test_local", STRIPE_WEBHOOK_SECRET: WEBHOOK_SECRET,
	PEPPER: "local-service-pepper", EMAIL_API_KEY: "none", EMAIL_API_BASE: `http://127.0.0.1:${AID_PORT}`,
	PRICE_MONTHLY: "price_month", PRICE_YEARLY: "price_year",
	// The deployed service is by invitation until version 1.0 (wrangler.jsonc); a run on this
	// machine tries the open service, as it will be then.
	INVITE_ONLY: "0",
};
const args = ["dev", "--local", "--port", String(PORT), "--ip", "127.0.0.1", "--persist-to", state, "--show-interactive-dev-session=false"];
for (const [k, v] of Object.entries(vars)) args.push("--var", `${k}:${v}`);
dev = spawn(bin, args, { cwd: here, env, stdio: ["ignore", "pipe", "pipe"] });
dev.stderr.on("data", (c) => process.stderr.write(c));
dev.on("exit", (code) => {
	console.log("the service stopped", code ?? "");
	stop();
});
for (let i = 0; ; i++) {
	try {
		if ((await fetch(`${base}/v1/health`)).ok) break;
	} catch {
		// not up yet
	}
	if (i > 120) {
		console.error("the service did not start");
		stop();
		break;
	}
	await new Promise((r) => setTimeout(r, 500));
}
console.log(`ready: the service at ${base}, the stand-in at http://127.0.0.1:${AID_PORT}`);
