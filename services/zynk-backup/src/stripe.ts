// Stripe, spoken to directly over HTTPS: four calls and the check of a webhook's signature.

import type { Deps, Env } from "./types";
import { HttpError, hmacHex, intVar, sameText } from "./util";

const STRIPE = "https://api.stripe.com";

export interface StripeSubscription {
	id: string;
	customer: string;
	/** Stripe's word: active, trialing, past_due, canceled, unpaid, incomplete, incomplete_expired, paused. */
	status: string;
	periodEnd: number | null;
	cancelAtPeriodEnd: boolean;
	priceId: string | null;
	/** The account this subscription was bought for, as the payment page was told. */
	accountId: string | null;
}

/* eslint-disable @typescript-eslint/no-explicit-any */
type Json = any;

async function call(env: Env, deps: Deps, method: "GET" | "POST", path: string, params?: Record<string, string>): Promise<Json> {
	if (!env.STRIPE_SECRET_KEY) throw new HttpError(503, "not_ready", "Payments are not set up yet.");
	const headers: Record<string, string> = { authorization: `Bearer ${env.STRIPE_SECRET_KEY}` };
	const init: RequestInit = { method, headers };
	if (params) {
		headers["content-type"] = "application/x-www-form-urlencoded";
		init.body = new URLSearchParams(params).toString();
	}
	// The kind of call, without the id that follows it.
	const kind = path.split("/").slice(0, 3).join("/");
	let r: Response;
	try {
		r = await deps.fetch(`${env.STRIPE_API_BASE || STRIPE}${path}`, init);
	} catch {
		console.error(`stripe ${method} ${kind}: not reached`);
		throw new HttpError(502, "payments_unreachable", "The payment service could not be reached. Try again in a minute.");
	}
	const body = (await r.json().catch(() => null)) as Json;
	if (!r.ok || body === null) {
		console.error(`stripe ${method} ${kind}: ${r.status} ${body?.error?.type ?? ""} ${body?.error?.code ?? ""}`);
		throw new HttpError(502, "payments_refused", "The payment service did not accept the request. Try again in a minute.");
	}
	return body;
}

export interface CheckoutFor {
	accountId: string;
	email: string;
	/** Stripe's customer, when this account has paid before. */
	customerId: string | null;
}

/**
 * Starts a payment page for one of the two prices and returns its address. The payment
 * carries the account's id, which is how it finds its way back; the address shown on
 * the page is the one the person already proved is theirs.
 */
export async function createCheckout(env: Env, deps: Deps, plan: "monthly" | "yearly", who: CheckoutFor): Promise<string> {
	const price = plan === "yearly" ? env.PRICE_YEARLY : env.PRICE_MONTHLY;
	if (!price) throw new HttpError(503, "not_ready", "Payments are not set up yet.");
	const p: Record<string, string> = {
		mode: "subscription",
		"line_items[0][price]": price,
		"line_items[0][quantity]": "1",
		success_url: env.CHECKOUT_SUCCESS_URL,
		cancel_url: env.CHECKOUT_CANCEL_URL,
		client_reference_id: who.accountId,
		"metadata[account_id]": who.accountId,
		"subscription_data[metadata][account_id]": who.accountId,
	};
	if (who.customerId) p.customer = who.customerId;
	else p.customer_email = who.email;
	const trial = intVar(env.TRIAL_DAYS, 0);
	if (trial > 0) p["subscription_data[trial_period_days]"] = String(trial);
	const session = await call(env, deps, "POST", "/v1/checkout/sessions", p);
	if (typeof session?.url !== "string" || !session.url.startsWith("https://")) {
		throw new HttpError(502, "payments_refused", "The payment service did not accept the request. Try again in a minute.");
	}
	return session.url;
}

/** The page where a customer changes their card or cancels. Stripe runs it. */
export async function createPortal(env: Env, deps: Deps, customerId: string): Promise<string> {
	const session = await call(env, deps, "POST", "/v1/billing_portal/sessions", {
		customer: customerId,
		return_url: env.PORTAL_RETURN_URL,
	});
	if (typeof session?.url !== "string" || !session.url.startsWith("https://")) {
		throw new HttpError(502, "payments_refused", "The payment service did not accept the request. Try again in a minute.");
	}
	return session.url;
}

/** The subscription as Stripe holds it now, which is the truth whatever order events arrive in. */
export async function getSubscription(env: Env, deps: Deps, id: string): Promise<StripeSubscription> {
	if (!/^sub_[A-Za-z0-9_]{1,200}$/.test(id)) throw new HttpError(400, "bad_request", "The request was not understood.");
	return parseSubscription(await call(env, deps, "GET", `/v1/subscriptions/${id}`));
}

/**
 * Ends a subscription now, so that no further payment is taken. Returns when it is ended,
 * and also when Stripe says it was ended before or does not know it: either way nothing
 * is left to stop. Any other refusal is thrown, and the caller removes nothing.
 */
export async function cancelSubscription(env: Env, deps: Deps, id: string): Promise<void> {
	if (!env.STRIPE_SECRET_KEY) throw new HttpError(503, "not_ready", "Payments are not set up yet.");
	let r: Response;
	try {
		r = await deps.fetch(`${env.STRIPE_API_BASE || STRIPE}/v1/subscriptions/${id}`, { method: "DELETE", headers: { authorization: `Bearer ${env.STRIPE_SECRET_KEY}` } });
	} catch {
		console.error("stripe DELETE /v1/subscriptions: not reached");
		throw new HttpError(502, "payments_unreachable", "The payment service could not be reached. Try again in a minute.");
	}
	if (r.ok) return;
	const body = (await r.json().catch(() => null)) as Json;
	if (r.status === 404 || body?.error?.code === "resource_missing") return;
	// Refused for another reason: it may be ended there already.
	try {
		const now = await getSubscription(env, deps, id);
		if (now.status === "canceled" || now.status === "incomplete_expired") return;
	} catch {
		// Falls through to the refusal below.
	}
	console.error(`stripe DELETE /v1/subscriptions: ${r.status} ${body?.error?.type ?? ""} ${body?.error?.code ?? ""}`);
	throw new HttpError(502, "payments_refused", "The payment service did not accept the request. Try again in a minute.");
}

export function parseSubscription(s: Json): StripeSubscription {
	const item = s?.items?.data?.[0];
	// Older API versions carry the period on the subscription, newer ones on its item.
	const end =
		typeof s?.current_period_end === "number" ? s.current_period_end
		: typeof item?.current_period_end === "number" ? item.current_period_end
		: null;
	return {
		id: String(s?.id ?? ""),
		customer: typeof s?.customer === "string" ? s.customer : String(s?.customer?.id ?? ""),
		status: String(s?.status ?? "unknown"),
		periodEnd: end,
		cancelAtPeriodEnd: s?.cancel_at_period_end === true,
		priceId: typeof item?.price?.id === "string" ? item.price.id : null,
		accountId: typeof s?.metadata?.account_id === "string" && /^[a-f0-9]{32}$/.test(s.metadata.account_id) ? s.metadata.account_id : null,
	};
}

/**
 * True when `header` (Stripe-Signature) carries a valid signature of `payload` made
 * within the last `tolerance` seconds. The signed text is "<time>.<payload>".
 */
export async function verifyWebhook(secret: string | undefined, payload: string, header: string | null, now: number, tolerance = 300): Promise<boolean> {
	if (!secret || !header) return false;
	let time = "";
	const signatures: string[] = [];
	for (const part of header.split(",")) {
		const i = part.indexOf("=");
		if (i < 0) continue;
		const k = part.slice(0, i).trim();
		const v = part.slice(i + 1).trim();
		if (k === "t") time = v;
		else if (k === "v1") signatures.push(v);
	}
	if (!/^\d{1,12}$/.test(time) || signatures.length === 0) return false;
	if (Math.abs(now - Number(time)) > tolerance) return false;
	const want = await hmacHex(secret, `${time}.${payload}`);
	let ok = false;
	for (const s of signatures) if (sameText(s, want)) ok = true;
	return ok;
}
