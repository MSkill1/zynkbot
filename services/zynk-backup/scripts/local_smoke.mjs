// A run of the whole service over real HTTP on this machine: `wrangler dev` with a
// local database and local storage, and a stand-in for Stripe. Nothing leaves the
// machine. Usage: node scripts/local_smoke.mjs
//
// The unit tests call the service's code directly; this checks what they cannot:
// real requests, real body sizes, and a backup larger than one part.

import { spawn, execFileSync } from "node:child_process";
import { createHmac, createHash, randomBytes } from "node:crypto";
import http from "node:http";
import { mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const here = path.dirname(path.dirname(new URL(import.meta.url).pathname));
const PORT = 8791;
const STRIPE_PORT = 8792;
const WEBHOOK_SECRET = "whsec_local_smoke";
const state = mkdtempSync(path.join(os.tmpdir(), "zynk-backup-smoke-"));
const bin = path.join(here, "node_modules", ".bin", "wrangler");
const base = `http://127.0.0.1:${PORT}`;

// --- A stand-in for Stripe and for the email provider ---
const sessions = [];
const emails = [];
const stripe = http.createServer((req, res) => {
	let body = "";
	req.on("data", (c) => (body += c));
	req.on("end", () => {
		const send = (code, obj) => {
			res.writeHead(code, { "content-type": "application/json" });
			res.end(JSON.stringify(obj));
		};
		if (req.method === "POST" && req.url === "/emails") {
			emails.push(JSON.parse(body));
			return send(200, { id: "email_local" });
		}
		if (req.method === "POST" && req.url === "/v1/checkout/sessions") {
			sessions.push(Object.fromEntries(new URLSearchParams(body)));
			return send(200, { id: "cs_local_1", url: "https://checkout.stripe.test/cs_local_1" });
		}
		if (req.method === "GET" && req.url === "/v1/subscriptions/sub_local_1") {
			return send(200, { id: "sub_local_1", customer: "cus_local_1", status: "active", cancel_at_period_end: false,
				metadata: { account_id: sessions[0]?.client_reference_id },
				items: { data: [{ price: { id: "price_month" }, current_period_end: Math.floor(Date.now() / 1000) + 30 * 86400 }] } });
		}
		send(404, { error: { type: "unknown" } });
	});
});

function fail(msg) {
	console.error("FAILED:", msg);
	process.exitCode = 1;
	throw new Error(msg);
}
const check = (cond, msg) => (cond ? console.log("  ok:", msg) : fail(msg));

async function waitForService() {
	for (let i = 0; i < 120; i++) {
		try {
			const r = await fetch(`${base}/v1/health`);
			if (r.ok) return;
		} catch {
			// not up yet
		}
		await new Promise((r) => setTimeout(r, 500));
	}
	fail("the service did not start");
}

let dev;
try {
	await new Promise((r) => stripe.listen(STRIPE_PORT, "127.0.0.1", r));
	const env = { ...process.env, CI: "true", WRANGLER_SEND_METRICS: "false" };
	execFileSync(bin, ["d1", "migrations", "apply", "zynk-backup", "--local", "--persist-to", state], { cwd: here, env, stdio: "pipe" });
	const vars = {
		STRIPE_API_BASE: `http://127.0.0.1:${STRIPE_PORT}`, STRIPE_SECRET_KEY: "sk_test_local", STRIPE_WEBHOOK_SECRET: WEBHOOK_SECRET,
		PEPPER: "local-smoke-pepper", EMAIL_API_KEY: "none", EMAIL_API_BASE: `http://127.0.0.1:${STRIPE_PORT}`,
		PRICE_MONTHLY: "price_month", PRICE_YEARLY: "price_year",
		// The deployed service is by invitation until version 1.0 (wrangler.jsonc); a run on this
		// machine tries the open service, as it will be then.
		INVITE_ONLY: "0",
	};
	const args = ["dev", "--local", "--port", String(PORT), "--ip", "127.0.0.1", "--persist-to", state, "--show-interactive-dev-session=false"];
	for (const [k, v] of Object.entries(vars)) args.push("--var", `${k}:${v}`);
	dev = spawn(bin, args, { cwd: here, env, stdio: ["ignore", "pipe", "pipe"] });
	let log = "";
	dev.stdout.on("data", (c) => (log += c));
	dev.stderr.on("data", (c) => (log += c));
	await waitForService();
	console.log("service is up");

	const post = (p, body, headers = {}) => fetch(base + p, { method: "POST", headers: { "content-type": "application/json", ...headers }, body: typeof body === "string" ? body : JSON.stringify(body) });

	// 1. The person proves their address: a code is emailed, typed in, and traded for a pass.
	let r = await post("/v1/signin/start", { email: "Smoke@Example.com" });
	check(r.status === 200 && emails.length === 1 && emails[0].to[0] === "smoke@example.com", "a code is emailed to the address");
	const code = /code for Zynk Backup is (\d{4} \d{4})/.exec(emails[0].text)?.[1];
	check((await post("/v1/signin/verify", { email: "smoke@example.com", code: "00000000" })).status === 400, "a wrong code is refused");
	r = await post("/v1/signin/verify", { email: "smoke@example.com", code });
	let got = await r.json();
	check(r.status === 200 && typeof got.token === "string" && got.account.status === "none", "the right code gives a pass, with nothing paid yet");
	const auth = { authorization: `Bearer ${got.token}` };
	check((await post("/v1/backups", { size: 10, kdf: "raw" }, auth)).status === 402, "nothing can be stored before paying");

	// 2. The signed-in app starts a payment.
	check((await post("/v1/checkout", { plan: "monthly" })).status === 401, "a payment cannot be started without the pass");
	r = await post("/v1/checkout", { plan: "monthly" }, auth);
	check(r.status === 200 && (await r.json()).url.startsWith("https://checkout.stripe.test/"), "checkout returns the payment page");
	check(/^[a-f0-9]{32}$/.test(sessions[0]?.client_reference_id) && sessions[0].customer_email === "smoke@example.com", "the payment carries the account and the proved address");

	// 3. Stripe reports the payment, signed.
	const event = JSON.stringify({ id: "evt_local_1", type: "checkout.session.completed", data: { object: {
		mode: "subscription", subscription: "sub_local_1", customer: "cus_local_1", client_reference_id: sessions[0].client_reference_id } } });
	const t = Math.floor(Date.now() / 1000);
	const sig = createHmac("sha256", WEBHOOK_SECRET).update(`${t}.${event}`).digest("hex");
	check((await post("/v1/stripe/webhook", event, { "stripe-signature": `t=${t},v1=${"0".repeat(64)}` })).status === 400, "a forged message is refused");
	r = await post("/v1/stripe/webhook", event, { "stripe-signature": `t=${t},v1=${sig}` });
	if (r.status !== 200) console.error("  the webhook answered", r.status, await r.text(), "\n", log.slice(-1500));
	check(r.status === 200, "the signed message is accepted");
	got = { account: await (await fetch(`${base}/v1/account`, { headers: auth })).json() };
	check(got.account.can_upload === true && /^[a-f0-9]{64}$/.test(got.account.salt), "the account is active and has its own salt");

	// 4. A backup larger than two parts, sent over real HTTP.
	const part = got.account.part_bytes;
	const file = randomBytes(part * 2 + 123_457);
	const sha = createHash("sha256").update(file).digest("hex");
	r = await post("/v1/backups", { size: file.length, kdf: "argon2id-v2", sha256: sha }, auth);
	const plan = await r.json();
	check(r.status === 201 && plan.parts === 3, `an upload of ${file.length} bytes is planned in 3 parts`);
	r = await fetch(`${base}/v1/backups/${plan.id}/parts/1`, { method: "PUT", headers: auth, body: file.subarray(0, 1000) });
	check(r.status === 400, "a part of the wrong size is refused");
	for (let n = 1; n <= plan.parts; n++) {
		r = await fetch(`${base}/v1/backups/${plan.id}/parts/${n}`, { method: "PUT", headers: auth, body: file.subarray((n - 1) * part, n * part) });
		if (r.status !== 200) fail(`part ${n} answered ${r.status}: ${await r.text()}`);
	}
	console.log("  ok: three parts sent");
	r = await post(`/v1/backups/${plan.id}/complete`, {}, auth);
	check(r.status === 200, "the backup is joined");

	// 5. It comes back the same.
	r = await fetch(`${base}/v1/backups/latest/content`, { headers: auth });
	const back = Buffer.from(await r.arrayBuffer());
	check(r.status === 200 && back.length === file.length, "the backup comes back at full length");
	check(createHash("sha256").update(back).digest("hex") === sha, "and byte for byte the same");
	check(r.headers.get("x-zynk-sha256") === sha && r.headers.get("x-zynk-kdf") === "argon2id-v2", "with what the app said about it");
	check(r.headers.get("content-length") === String(file.length), "and its length stated, for a progress bar");

	// 6. Without the pass there is nothing.
	check((await fetch(`${base}/v1/backups/latest/content`)).status === 401, "no pass, no backup");
	check((await fetch(`${base}/v1/backups/latest/content`, { headers: { authorization: "Bearer " + "x".repeat(43) } })).status === 401, "a made-up pass, no backup");
	console.log(process.exitCode ? "SMOKE RUN FAILED" : "SMOKE RUN PASSED");
	if (process.exitCode) console.error(log.slice(-3000));
} finally {
	dev?.kill("SIGTERM");
	stripe.close();
	await new Promise((r) => setTimeout(r, 800));
	rmSync(state, { recursive: true, force: true });
}
