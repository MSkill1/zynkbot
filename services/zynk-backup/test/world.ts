// A small world for the tests: the service itself, a stand-in for Stripe, a mailbox
// that keeps what would have been sent, and a clock that only moves when told to.

import { createExecutionContext, waitOnExecutionContext } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { handle } from "../src/index";
import type { Deps, Email, Env } from "../src/types";
import { hmacHex } from "../src/util";

/* eslint-disable @typescript-eslint/no-explicit-any */

export const DAY = 86_400;

export class StandInStripe {
	sessions: { id: string; params: Record<string, string> }[] = [];
	subscriptions = new Map<string, any>();
	calls: { method: string; path: string; params: Record<string, string>; auth: string }[] = [];
	failNext = false;

	async fetch(input: string, init?: RequestInit): Promise<Response> {
		const url = new URL(input);
		const method = init?.method ?? "GET";
		const params = Object.fromEntries(new URLSearchParams(typeof init?.body === "string" ? init.body : ""));
		const auth = new Headers(init?.headers).get("authorization") ?? "";
		this.calls.push({ method, path: url.pathname, params, auth });
		if (this.failNext) {
			this.failNext = false;
			return Response.json({ error: { type: "api_error" } }, { status: 500 });
		}
		if (method === "POST" && url.pathname === "/v1/checkout/sessions") {
			const id = `cs_test_${this.sessions.length + 1}`;
			this.sessions.push({ id, params });
			return Response.json({ id, url: `https://checkout.stripe.test/${id}` });
		}
		if (method === "POST" && url.pathname === "/v1/billing_portal/sessions") {
			return Response.json({ url: `https://billing.stripe.test/${params.customer}` });
		}
		const m = /^\/v1\/subscriptions\/(sub_\w+)$/.exec(url.pathname);
		if (method === "GET" && m) {
			const s = this.subscriptions.get(m[1] as string);
			return s ? Response.json(s) : Response.json({ error: { type: "invalid_request_error", code: "resource_missing" } }, { status: 404 });
		}
		// Ending a subscription: it is marked ended; one already ended, or unknown, is "missing".
		if (method === "DELETE" && m) {
			const s = this.subscriptions.get(m[1] as string);
			if (!s || s.status === "canceled") return Response.json({ error: { type: "invalid_request_error", code: "resource_missing" } }, { status: 404 });
			s.status = "canceled";
			return Response.json(s);
		}
		return Response.json({ error: { type: "unknown" } }, { status: 404 });
	}

	/** Sets what Stripe would answer for a subscription. */
	set(id: string, customer: string, status: string, periodEnd: number, o: { price?: string; cancelAtPeriodEnd?: boolean; accountId?: string } = {}): void {
		this.subscriptions.set(id, {
			id,
			customer,
			status,
			cancel_at_period_end: o.cancelAtPeriodEnd ?? false,
			metadata: o.accountId ? { account_id: o.accountId } : {},
			items: { data: [{ price: { id: o.price ?? "price_month" }, current_period_end: periodEnd }] },
		});
	}
}

export interface CallOptions {
	json?: unknown;
	body?: BodyInit;
	token?: string;
	headers?: Record<string, string>;
}

export class World {
	now = 1_800_000_000;
	emails: Email[] = [];
	stripe = new StandInStripe();
	settings: Partial<Record<keyof Env, string>> = {};
	private events = 0;

	deps: Deps = {
		fetch: (input, init) => this.stripe.fetch(input, init),
		now: () => this.now,
		sendEmail: async (_env, msg) => {
			this.emails.push(msg);
		},
	};

	get env(): Env {
		return { ...env, ...this.settings } as Env;
	}

	async call(method: string, path: string, o: CallOptions = {}): Promise<Response> {
		const headers = new Headers(o.headers);
		let body: BodyInit | undefined;
		if (o.json !== undefined) {
			body = JSON.stringify(o.json);
			headers.set("content-type", "application/json");
		} else if (o.body !== undefined) {
			body = o.body;
			// As a real client does: the size of what is sent is stated up front.
			if (o.body instanceof Uint8Array && !headers.has("content-length")) headers.set("content-length", String(o.body.byteLength));
		}
		if (o.token) headers.set("authorization", `Bearer ${o.token}`);
		const ctx = createExecutionContext();
		const init: RequestInit = { method, headers };
		if (body !== undefined) init.body = body;
		const response = await handle(new Request(`https://backup.test${path}`, init), this.env, ctx, this.deps);
		await waitOnExecutionContext(ctx);
		return response;
	}

	/** Sends an event the way Stripe does, signed with the webhook's secret. */
	async event(type: string, object: unknown, id?: string): Promise<Response> {
		const raw = JSON.stringify({ id: id ?? `evt_${++this.events}`, type, data: { object } });
		const signature = await hmacHex("whsec_stand_in", `${this.now}.${raw}`);
		return this.call("POST", "/v1/stripe/webhook", { body: raw, headers: { "stripe-signature": `t=${this.now},v1=${signature}` } });
	}

	/** The code in the newest email, as a person would read it. */
	lastCode(): string {
		const m = /code for Zynk Backup is (\d{4} \d{4})/.exec(this.emails.at(-1)?.text ?? "");
		if (!m) throw new Error("no code in the newest email");
		return m[1] as string;
	}

	/** Proves an address is theirs and returns the device's pass. `from` is where the request comes from. */
	async signIn(email: string, from = "192.0.2.200"): Promise<string> {
		const headers = { "cf-connecting-ip": from };
		const asked = await this.call("POST", "/v1/signin/start", { json: { email }, headers });
		if (asked.status !== 200) throw new Error(`asking for a code answered ${asked.status}`);
		const done = await this.call("POST", "/v1/signin/verify", { json: { email, code: this.lastCode() }, headers });
		if (done.status !== 200) throw new Error(`the code answered ${done.status}`);
		return ((await done.json()) as { token: string }).token;
	}

	/** A whole purchase: the person signs in, starts a payment, pays, and Stripe reports it. Returns the pass. */
	async subscribe(email: string, n = 1, plan: "monthly" | "yearly" = "monthly"): Promise<string> {
		const token = await this.signIn(email, `192.0.2.${n}`);
		await this.pay(token, n, plan);
		return token;
	}

	/** The signed-in device starts a payment, and Stripe reports that it went through. */
	async pay(token: string, n: number, plan: "monthly" | "yearly" = "monthly"): Promise<void> {
		const started = await this.call("POST", "/v1/checkout", { token, json: { plan } });
		if (started.status !== 200) throw new Error(`checkout answered ${started.status}: ${await started.text()}`);
		const accountId = this.stripe.sessions.at(-1)!.params.client_reference_id as string;
		this.stripe.set(`sub_${n}`, `cus_${n}`, "active", this.now + 30 * DAY, { price: plan === "yearly" ? "price_year" : "price_month", accountId });
		const told = await this.event("checkout.session.completed", {
			mode: "subscription", subscription: `sub_${n}`, customer: `cus_${n}`, client_reference_id: accountId,
		});
		if (told.status !== 200) throw new Error(`the payment message answered ${told.status}`);
	}

	/** Stripe now reports this status for the subscription, and says so. */
	async status(n: number, status: string, periodEnd = this.now + 30 * DAY): Promise<void> {
		const accountId = this.stripe.subscriptions.get(`sub_${n}`)?.metadata?.account_id as string | undefined;
		this.stripe.set(`sub_${n}`, `cus_${n}`, status, periodEnd, accountId ? { accountId } : {});
		await this.event("customer.subscription.updated", { id: `sub_${n}` });
	}

	async account(token: string): Promise<any> {
		return (await this.call("GET", "/v1/account", { token })).json();
	}

	/** Sends a whole backup in parts and returns its id. */
	async upload(token: string, bytes: Uint8Array, kdf = "argon2id-v2"): Promise<string> {
		const begun = await this.call("POST", "/v1/backups", { token, json: { size: bytes.byteLength, kdf } });
		if (begun.status !== 201) throw new Error(`begin answered ${begun.status}: ${await begun.text()}`);
		const plan = (await begun.json()) as { id: string; part_bytes: number; parts: number };
		for (let n = 1; n <= plan.parts; n++) {
			const part = bytes.slice((n - 1) * plan.part_bytes, n * plan.part_bytes);
			const sent = await this.call("PUT", `/v1/backups/${plan.id}/parts/${n}`, { token, body: part });
			if (sent.status !== 200) throw new Error(`part ${n} answered ${sent.status}: ${await sent.text()}`);
		}
		const done = await this.call("POST", `/v1/backups/${plan.id}/complete`, { token });
		if (done.status !== 200) throw new Error(`complete answered ${done.status}: ${await done.text()}`);
		return plan.id;
	}
}

/** Bytes that are not all alike, so a part put in the wrong place would show. */
export function pattern(size: number, seed = 1): Uint8Array {
	const b = new Uint8Array(size);
	let x = seed >>> 0;
	for (let i = 0; i < size; i++) {
		x = (Math.imul(x, 1664525) + 1013904223) >>> 0;
		b[i] = x >>> 24;
	}
	return b;
}

/** An empty database and empty storage for each test. */
export async function freshStart(): Promise<void> {
	// Children before parents, for the tables that refer to an account.
	const tables = ["backup_parts", "backups", "tokens", "codes", "limits", "stripe_events", "accounts", "invites"];
	await env.DB.batch(tables.map((t) => env.DB.prepare(`DELETE FROM ${t}`)));
	for (;;) {
		const listed = await env.BACKUPS.list();
		if (listed.objects.length === 0) break;
		await env.BACKUPS.delete(listed.objects.map((o) => o.key));
	}
}

export { env };
