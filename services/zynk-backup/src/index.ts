// Zynk Backup: the service between the app, Stripe and the storage.
//
// What it does: lets a person prove an email address is theirs, takes a payment for
// that account through Stripe, and stores and returns backups that were locked on the
// person's device before they left it. What it never holds: a backup key, a
// passphrase, or anything readable from a backup.

import {
	type SignedIn, allow, applySubscription, authenticate, callerKey, canDownload, canUpload,
	endForCustomer, finishSignIn, issueToken, mayEnter, normalEmail, revokeAllTokens, revokeToken, startSignIn,
} from "./accounts";
import { beginUpload, completeUpload, download, latestBackup, listBackups, maxBytes, partBytes, uploadPart } from "./backups";
import { cleanup } from "./cleanup";
import { deleteAccount } from "./delete_account";
import { sendEmail } from "./email";
import { receiveReport } from "./reports";
import { createCheckout, createPortal, getSubscription, verifyWebhook } from "./stripe";
import type { Account, Deps, Env } from "./types";
import { HttpError, json, readJson, readText } from "./util";

const HOUR = 3600;

/** What the website's own page may call from a browser. Everything else is for the app only. */
const FOR_THE_WEBSITE = new Set(["/v1/signin/start", "/v1/signin/verify", "/v1/checkout", "/v1/account", "/v1/account/delete", "/v1/portal"]);

/** What the request to delete an account must carry, so that a stray or repeated request removes nothing. */
const DELETE_WORDS = "delete my account";

export async function handle(request: Request, env: Env, ctx: ExecutionContext, deps: Deps): Promise<Response> {
	const path = new URL(request.url).pathname;
	const cors = FOR_THE_WEBSITE.has(path) ? corsHeaders(env, request) : {};
	if (request.method === "OPTIONS" && FOR_THE_WEBSITE.has(path)) return new Response(null, { status: 204, headers: cors });
	try {
		return withHeaders(await route(request, env, ctx, deps, path), cors);
	} catch (e) {
		if (e instanceof HttpError) return json({ error: e.code, message: e.message, ...e.extra }, e.status, cors);
		console.error("unexpected:", String((e as Error)?.message ?? e).slice(0, 200));
		return json({ error: "server", message: "Something went wrong on our side. Try again in a minute." }, 500, cors);
	}
}

function withHeaders(response: Response, extra: Record<string, string>): Response {
	if (Object.keys(extra).length === 0) return response;
	const headers = new Headers(response.headers);
	for (const [k, v] of Object.entries(extra)) headers.set(k, v);
	return new Response(response.body, { status: response.status, headers });
}

function corsHeaders(env: Env, request: Request): Record<string, string> {
	const origin = request.headers.get("origin");
	const allowed = (env.SITE_ORIGIN ?? "").split(",").map((s) => s.trim()).filter(Boolean);
	if (!origin || !allowed.includes(origin)) return {};
	return {
		"access-control-allow-origin": origin,
		"access-control-allow-methods": "GET, POST, OPTIONS",
		"access-control-allow-headers": "content-type, authorization",
		"access-control-max-age": "600",
		vary: "origin",
	};
}

async function route(request: Request, env: Env, ctx: ExecutionContext, deps: Deps, path: string): Promise<Response> {
	const method = request.method;
	const now = deps.now();

	if (path === "/v1/health" && method === "GET") return json({ ok: true });

	// --- Open to anyone ---
	if (path === "/v1/signin/start" && method === "POST") {
		const body = await readJson(request);
		const email = normalEmail(body.email);
		if (!email) throw new HttpError(400, "bad_email", "That does not look like an email address.");
		if (!(await allow(env, `signin-ip:${await callerKey(env, request)}`, 10, HOUR, now))) throw tooOften();
		if (!(await mayEnter(env, email))) {
			throw new HttpError(403, "not_open", "Zynk Backup is not open yet. It opens with Zynkbot version 1.0.");
		}
		await startSignIn(env, deps, email, now);
		return json({ ok: true });
	}
	if (path === "/v1/signin/verify" && method === "POST") {
		const body = await readJson(request);
		const email = normalEmail(body.email);
		if (!email || typeof body.code !== "string" || body.code.length > 40) {
			throw new HttpError(400, "bad_code", "That code is not right, or it has run out. If you asked more than once, only the newest email's code works. Or ask for a new one.");
		}
		if (!(await allow(env, `verify-ip:${await callerKey(env, request)}`, 30, HOUR, now))) throw tooOften();
		const account = await finishSignIn(env, email, body.code, now);
		const token = await issueToken(env, account.id, now);
		return json({ token, account: await accountView(env, account, now) });
	}
	if (path === "/v1/stripe/webhook" && method === "POST") return webhook(request, env, deps, now);
	// A problem report from the app. No sign-in: the people who most need it have no account.
	if (path === "/v1/report" && method === "POST") return receiveReport(request, env, deps, now);

	// --- For a signed-in device ---
	if (path === "/v1/account" || path === "/v1/account/delete" || path === "/v1/checkout" || path === "/v1/portal" || path === "/v1/signout" || path === "/v1/signout-all" || path === "/v1/backups" || path.startsWith("/v1/backups/")) {
		const who = await authenticate(request, env, ctx, now);
		const answer = await signedIn(request, env, deps, who, path, method, now);
		if (answer) return answer;
	}
	throw new HttpError(404, "not_found", "There is nothing at this address.");
}

function tooOften(): HttpError {
	return new HttpError(429, "slow_down", "Too many tries. Wait a while and try again.");
}

async function accountView(env: Env, a: Account, now: number): Promise<Record<string, unknown>> {
	return {
		email: a.email,
		// "none" until a payment arrives; then Stripe's word for the subscription, or "free".
		status: a.status,
		plan: a.plan,
		paid_until: a.period_end,
		ends_at_period_end: a.cancel_at_period_end === 1,
		restore_until: a.grace_until,
		can_upload: canUpload(a),
		can_download: canDownload(a, now),
		// This account's own salt for turning a passphrase into a key. Not a secret.
		salt: a.kdf_salt,
		max_bytes: maxBytes(env),
		part_bytes: partBytes(env),
		latest: await latestBackup(env, a),
	};
}

async function signedIn(request: Request, env: Env, deps: Deps, who: SignedIn, path: string, method: string, now: number): Promise<Response | null> {
	const a = who.account;
	if (path === "/v1/account" && method === "GET") return json(await accountView(env, a, now));
	// "Delete my account": the subscription is ended, then the backups, the passes and the
	// account itself are removed. Nothing about the address is left here afterwards.
	if (path === "/v1/account/delete" && method === "POST") {
		const body = await readJson(request);
		if (body.confirm !== DELETE_WORDS) throw new HttpError(400, "bad_request", "The request was not understood.");
		if (!(await allow(env, `delete:${a.id}`, 5, HOUR, now))) throw tooOften();
		await deleteAccount(env, deps, a);
		return json({ ok: true });
	}
	if (path === "/v1/checkout" && method === "POST") {
		const body = await readJson(request);
		const plan = body.plan === "monthly" || body.plan === "yearly" ? body.plan : null;
		if (!plan) throw new HttpError(400, "bad_request", "The request was not understood.");
		// One subscription per account: a second purchase is stopped before any money moves.
		if (canUpload(a)) throw new HttpError(409, "already_subscribed", "This account already has Zynk Backup.");
		if (!(await allow(env, `checkout:${a.id}`, 20, HOUR, now))) throw tooOften();
		return json({ url: await createCheckout(env, deps, plan, { accountId: a.id, email: a.email, customerId: a.stripe_customer_id }) });
	}
	if (path === "/v1/portal" && method === "POST") {
		if (!a.stripe_customer_id) throw new HttpError(409, "no_payment_account", "This account has no card on file to manage.");
		return json({ url: await createPortal(env, deps, a.stripe_customer_id) });
	}
	if (path === "/v1/signout" && method === "POST") {
		await revokeToken(env, who.tokenHash);
		return json({ ok: true });
	}
	if (path === "/v1/signout-all" && method === "POST") {
		await revokeAllTokens(env, a.id);
		return json({ ok: true });
	}
	if (path === "/v1/backups" && method === "GET") return json({ backups: await listBackups(env, a) });
	if (path === "/v1/backups" && method === "POST") return json(await beginUpload(env, a, await readJson(request), now), 201);
	let m = /^\/v1\/backups\/([a-f0-9]{32})\/parts\/(\d{1,5})$/.exec(path);
	if (m && method === "PUT") return json(await uploadPart(env, a, m[1] as string, Number(m[2]), request));
	m = /^\/v1\/backups\/([a-f0-9]{32})\/complete$/.exec(path);
	if (m && method === "POST") return json(await completeUpload(env, a, m[1] as string, now));
	m = /^\/v1\/backups\/([a-f0-9]{32}|latest)\/content$/.exec(path);
	if (m && method === "GET") return download(env, a, m[1] as string, now);
	return null;
}

// --- Stripe's messages ---

async function webhook(request: Request, env: Env, deps: Deps, now: number): Promise<Response> {
	const raw = await readText(request, 1_000_000);
	if (!(await verifyWebhook(env.STRIPE_WEBHOOK_SECRET, raw, request.headers.get("stripe-signature"), now))) {
		throw new HttpError(400, "bad_signature", "The signature on this message is not valid.");
	}
	/* eslint-disable @typescript-eslint/no-explicit-any */
	let event: any;
	try {
		event = JSON.parse(raw);
	} catch {
		throw new HttpError(400, "bad_request", "The request was not understood.");
	}
	if (typeof event?.id !== "string" || typeof event?.type !== "string") throw new HttpError(400, "bad_request", "The request was not understood.");
	const seen = await env.DB.prepare("SELECT 1 AS x FROM stripe_events WHERE id = ?").bind(event.id).first();
	if (seen) return json({ ok: true, repeat: true });
	await applyEvent(env, deps, event, now);
	// Recorded only after it was acted on: a failure above makes Stripe send it again,
	// and acting twice on the same event is harmless.
	await env.DB.prepare("INSERT OR IGNORE INTO stripe_events (id, received_at) VALUES (?, ?)").bind(event.id, now).run();
	return json({ ok: true });
}

async function applyEvent(env: Env, deps: Deps, event: any, now: number): Promise<void> {
	const o = event.data?.object ?? {};
	switch (event.type) {
		case "checkout.session.completed": {
			if (o.mode !== "subscription" || typeof o.subscription !== "string") return;
			// The account is the one whose signed-in device started this payment. The
			// address typed on the payment page plays no part.
			const accountId = typeof o.client_reference_id === "string" && /^[a-f0-9]{32}$/.test(o.client_reference_id) ? o.client_reference_id : null;
			const account = await applySubscription(env, now, await getSubscription(env, deps, o.subscription), accountId);
			if (!account) console.error("a payment arrived that belongs to no account; it needs a look by hand");
			return;
		}
		case "customer.subscription.created":
		case "customer.subscription.updated":
		case "customer.subscription.deleted":
		case "customer.subscription.paused":
		case "customer.subscription.resumed": {
			if (typeof o.id !== "string") return;
			// Asked afresh: events can arrive out of order, and the answer now is the truth.
			await applySubscription(env, now, await getSubscription(env, deps, o.id), null);
			return;
		}
		case "invoice.paid":
		case "invoice.payment_failed": {
			const id = typeof o.subscription === "string" ? o.subscription : o.parent?.subscription_details?.subscription;
			if (typeof id !== "string") return;
			await applySubscription(env, now, await getSubscription(env, deps, id), null);
			return;
		}
		// "customer.updated" is not acted on. An account's address is the one its owner proved
		// with a code, and it changes in no other way: until 2026-12-21 a new address typed at
		// Stripe moved the sign-in to it without proof that the person can read mail there.
		case "customer.deleted": {
			if (typeof o.id === "string") await endForCustomer(env, now, o.id);
			return;
		}
		default:
			return;
	}
}

const live: Deps = {
	fetch: (input, init) => fetch(input, init),
	now: () => Math.floor(Date.now() / 1000),
	sendEmail: (env, msg) => sendEmail(env, (input, init) => fetch(input, init), msg),
};

export default {
	fetch(request, env, ctx): Promise<Response> {
		return handle(request, env, ctx, live);
	},
	async scheduled(_controller, env, ctx): Promise<void> {
		ctx.waitUntil(cleanup(env, live.now()));
	},
} satisfies ExportedHandler<Env>;
