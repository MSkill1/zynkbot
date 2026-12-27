import { beforeEach, describe, expect, it } from "vitest";
import { parseSubscription, verifyWebhook } from "../src/stripe";
import { hmacHex } from "../src/util";
import { DAY, World, env, freshStart, pattern } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
});

const accounts = async () => (await env.DB.prepare("SELECT email, status, plan, stripe_customer_id AS customer, stripe_subscription_id AS subscription FROM accounts ORDER BY email").all<any>()).results;

describe("paying", () => {
	it("attaches a payment to the account whose signed-in device started it", async () => {
		const token = await w.signIn("ann@example.com");
		expect(await w.account(token)).toMatchObject({ email: "ann@example.com", status: "none", can_upload: false, can_download: false, latest: null });

		const started = await w.call("POST", "/v1/checkout", { token, json: { plan: "yearly" } });
		expect(started.status).toBe(200);
		expect(((await started.json()) as any).url).toBe("https://checkout.stripe.test/cs_test_1");
		const sent = w.stripe.sessions[0]!.params;
		const id = (await env.DB.prepare("SELECT id FROM accounts").first<{ id: string }>())!.id;
		expect(sent.mode).toBe("subscription");
		expect(sent["line_items[0][price]"]).toBe("price_year");
		expect(sent.client_reference_id).toBe(id);
		expect(sent["subscription_data[metadata][account_id]"]).toBe(id);
		// The payment page shows the address that was already proved, not one typed afresh.
		expect(sent.customer_email).toBe("ann@example.com");
		expect(sent.customer).toBeUndefined();
		expect(sent.success_url).toBe("https://containai.ai/zynkbot/backup/thanks/");
		expect(w.stripe.calls.at(-1)!.auth).toBe("Bearer sk_test_stand_in");

		w.stripe.set("sub_1", "cus_1", "active", w.now + 365 * DAY, { price: "price_year", accountId: id });
		expect((await w.event("checkout.session.completed", { mode: "subscription", subscription: "sub_1", customer: "cus_1", client_reference_id: id })).status).toBe(200);
		// The same pass now has the subscription; nothing new was handed out by paying.
		expect(await w.account(token)).toMatchObject({ status: "active", plan: "yearly", can_upload: true, can_download: true, paid_until: w.now + 365 * DAY });
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM tokens").first<{ n: number }>())!.n).toBe(1);
	});

	it("needs a signed-in device", async () => {
		expect((await w.call("POST", "/v1/checkout", { json: { plan: "monthly" } })).status).toBe(401);
		expect(w.stripe.sessions.length).toBe(0);
	});

	it("cannot be used to get into someone else's account", async () => {
		const ann = await w.subscribe("ann@example.com", 1);
		const annBackup = await w.upload(ann, pattern(900, 3));
		// Mallory proves her own address, then pays, giving Ann's address at Stripe.
		const mallory = await w.signIn("mallory@example.com", "203.0.113.50");
		await w.call("POST", "/v1/checkout", { token: mallory, json: { plan: "monthly" } });
		const malloryId = w.stripe.sessions.at(-1)!.params.client_reference_id as string;
		w.stripe.set("sub_2", "cus_2", "active", w.now + 30 * DAY, { accountId: malloryId });
		await w.event("checkout.session.completed", {
			mode: "subscription", subscription: "sub_2", customer: "cus_2", client_reference_id: malloryId,
			customer_details: { email: "ann@example.com" }, customer_email: "ann@example.com",
		});
		// The payment went to Mallory's own account. Ann's is as it was, and out of reach.
		expect(await accounts()).toEqual([
			{ email: "ann@example.com", status: "active", plan: "monthly", customer: "cus_1", subscription: "sub_1" },
			{ email: "mallory@example.com", status: "active", plan: "monthly", customer: "cus_2", subscription: "sub_2" },
		]);
		expect((await w.account(mallory)).latest).toBeNull();
		expect((await w.call("GET", `/v1/backups/${annBackup}/content`, { token: mallory })).status).toBe(404);
		expect((await w.account(ann)).latest.id).toBe(annBackup);
	});

	it("changes nothing when a payment names no account, or one that does not exist", async () => {
		const ann = await w.subscribe("ann@example.com", 1);
		w.stripe.set("sub_7", "cus_7", "active", w.now + 30 * DAY);
		expect((await w.event("checkout.session.completed", { mode: "subscription", subscription: "sub_7", customer: "cus_7", customer_details: { email: "ann@example.com" } })).status).toBe(200);
		expect((await w.event("checkout.session.completed", { mode: "subscription", subscription: "sub_7", customer: "cus_7", client_reference_id: "f".repeat(32) })).status).toBe(200);
		expect(await accounts()).toEqual([{ email: "ann@example.com", status: "active", plan: "monthly", customer: "cus_1", subscription: "sub_1" }]);
		expect((await w.account(ann)).status).toBe("active");
	});

	it("stops a second purchase before any money moves", async () => {
		const token = await w.subscribe("ann@example.com");
		const before = w.stripe.sessions.length;
		const again = await w.call("POST", "/v1/checkout", { token, json: { plan: "yearly" } });
		expect(again.status).toBe(409);
		expect(((await again.json()) as any).error).toBe("already_subscribed");
		// Also while a failed card is being retried: that is fixed on Stripe's page, not by buying again.
		await w.status(1, "past_due");
		expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).status).toBe(409);
		expect(w.stripe.sessions.length).toBe(before);
	});

	it("lets a person whose subscription ended buy again, as the same customer at Stripe", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.status(1, "canceled");
		expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).status).toBe(200);
		const sent = w.stripe.sessions.at(-1)!.params;
		expect(sent.customer).toBe("cus_1");
		expect(sent.customer_email).toBeUndefined();
	});

	it("refuses a plan it does not sell", async () => {
		const token = await w.signIn("ann@example.com");
		expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "lifetime" } })).status).toBe(400);
		expect((await w.call("POST", "/v1/checkout", { token, body: "not json" })).status).toBe(400);
		expect(w.stripe.sessions.length).toBe(0);
	});

	it("says payments are not set up when a price is missing", async () => {
		const token = await w.signIn("ann@example.com");
		w.settings.PRICE_MONTHLY = "";
		const r = await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } });
		expect(r.status).toBe(503);
		expect(((await r.json()) as any).error).toBe("not_ready");
	});

	it("passes on a failure at Stripe as a plain refusal", async () => {
		const token = await w.signIn("ann@example.com");
		w.stripe.failNext = true;
		const r = await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } });
		expect(r.status).toBe(502);
		expect(((await r.json()) as any).error).toBe("payments_refused");
	});

	it("limits how often one account may start a payment", async () => {
		const token = await w.signIn("ann@example.com");
		for (let i = 0; i < 20; i++) expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).status).toBe(200);
		expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).status).toBe(429);
		w.now += 3600;
		expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).status).toBe(200);
	});

	it("opens Stripe's page for changing the card or cancelling", async () => {
		const token = await w.subscribe("ann@example.com");
		const r = await w.call("POST", "/v1/portal", { token });
		expect(r.status).toBe(200);
		expect(((await r.json()) as any).url).toBe("https://billing.stripe.test/cus_1");
		expect(w.stripe.calls.at(-1)!.params.return_url).toBe("https://containai.ai/zynkbot/backup/");
		// Someone who never paid has no such page.
		const other = await w.signIn("new@example.com", "203.0.113.7");
		expect((await w.call("POST", "/v1/portal", { token: other })).status).toBe(409);
	});
});

describe("the website's page", () => {
	it("may sign a person in and start a payment from a browser, and no other site may", async () => {
		const site = { origin: "https://containai.ai" };
		const preflight = await w.call("OPTIONS", "/v1/checkout", { headers: site });
		expect(preflight.status).toBe(204);
		expect(preflight.headers.get("access-control-allow-origin")).toBe("https://containai.ai");
		expect(preflight.headers.get("access-control-allow-headers")).toContain("authorization");

		const asked = await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" }, headers: site });
		expect(asked.headers.get("access-control-allow-origin")).toBe("https://containai.ai");
		// A refusal carries the permission too, or the page could not show why.
		const refused = await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: "00000000" }, headers: site });
		expect(refused.status).toBe(400);
		expect(refused.headers.get("access-control-allow-origin")).toBe("https://containai.ai");

		const elsewhere = await w.call("POST", "/v1/signin/start", { json: { email: "bob@example.com" }, headers: { origin: "https://elsewhere.example" } });
		expect(elsewhere.headers.get("access-control-allow-origin")).toBeNull();
		expect((await w.call("OPTIONS", "/v1/checkout", { headers: { origin: "https://elsewhere.example" } })).headers.get("access-control-allow-origin")).toBeNull();
	});

	it("is never given a browser's permission to fetch a backup", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.upload(token, pattern(300));
		const r = await w.call("GET", "/v1/backups/latest/content", { token, headers: { origin: "https://containai.ai" } });
		expect(r.status).toBe(200);
		expect(r.headers.get("access-control-allow-origin")).toBeNull();
		expect((await w.call("OPTIONS", "/v1/backups", { headers: { origin: "https://containai.ai" } })).status).toBe(401);
	});
});

describe("Stripe's messages", () => {
	it("are refused without a valid, recent signature", async () => {
		const raw = JSON.stringify({ id: "evt_x", type: "customer.deleted", data: { object: { id: "cus_1" } } });
		const good = await hmacHex("whsec_stand_in", `${w.now}.${raw}`);
		const send = (sig: string | null) => w.call("POST", "/v1/stripe/webhook", { body: raw, headers: sig === null ? {} : { "stripe-signature": sig } });
		expect((await send(null)).status).toBe(400);
		expect((await send(`t=${w.now},v1=${"0".repeat(64)}`)).status).toBe(400);
		expect((await send(`t=${w.now},v1=${await hmacHex("another-secret", `${w.now}.${raw}`)}`)).status).toBe(400);
		// A true signature that is ten minutes old is a replay.
		const old = w.now - 600;
		expect((await send(`t=${old},v1=${await hmacHex("whsec_stand_in", `${old}.${raw}`)}`)).status).toBe(400);
		// The body must be the one that was signed.
		expect((await w.call("POST", "/v1/stripe/webhook", { body: raw + " ", headers: { "stripe-signature": `t=${w.now},v1=${good}` } })).status).toBe(400);
		expect((await send(`t=${w.now},v1=${good}`)).status).toBe(200);
		// Two signatures, as during a change of secret: one good one is enough.
		expect(await verifyWebhook("whsec_stand_in", raw, `t=${w.now},v1=${"1".repeat(64)},v1=${good}`, w.now)).toBe(true);
		expect(await verifyWebhook("", raw, `t=${w.now},v1=${good}`, w.now)).toBe(false);
	});

	it("are acted on once each", async () => {
		const token = await w.subscribe("ann@example.com");
		w.stripe.set("sub_1", "cus_1", "canceled", w.now);
		expect(((await (await w.event("customer.subscription.updated", { id: "sub_1" }, "evt_same")).json()) as any).repeat).toBeUndefined();
		expect((await w.account(token)).status).toBe("canceled");
		// Stripe is asked again in the meantime; the repeated event changes nothing.
		w.stripe.set("sub_1", "cus_1", "active", w.now + 30 * DAY);
		expect(((await (await w.event("customer.subscription.updated", { id: "sub_1" }, "evt_same")).json()) as any).repeat).toBe(true);
		expect((await w.account(token)).status).toBe("canceled");
	});

	it("are asked for again when Stripe cannot be reached, and then take effect", async () => {
		const token = await w.subscribe("ann@example.com");
		w.stripe.set("sub_1", "cus_1", "past_due", w.now);
		w.stripe.failNext = true;
		expect((await w.event("customer.subscription.updated", { id: "sub_1" }, "evt_retry")).status).toBe(502);
		expect((await w.account(token)).status).toBe("active");
		expect((await w.event("customer.subscription.updated", { id: "sub_1" }, "evt_retry")).status).toBe(200);
		expect((await w.account(token)).status).toBe("past_due");
	});

	it("about an unknown customer or of an unknown kind change nothing", async () => {
		w.stripe.set("sub_9", "cus_9", "active", w.now + DAY);
		expect((await w.event("customer.subscription.created", { id: "sub_9" })).status).toBe(200);
		expect((await w.event("charge.succeeded", { id: "ch_1" })).status).toBe(200);
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM accounts").first<{ n: number }>())!.n).toBe(0);
	});

	it("take effect even when the news of the subscription arrives before the news of the payment", async () => {
		const token = await w.signIn("ann@example.com");
		await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } });
		const id = w.stripe.sessions[0]!.params.client_reference_id as string;
		w.stripe.set("sub_1", "cus_1", "active", w.now + 30 * DAY, { accountId: id });
		await w.event("customer.subscription.created", { id: "sub_1" });
		expect(await w.account(token)).toMatchObject({ status: "active", can_upload: true });
	});

	it("read the paid-through date from either place Stripe has put it", () => {
		const newer = parseSubscription({ id: "sub_1", customer: "cus_1", status: "active", metadata: { account_id: "a".repeat(32) }, items: { data: [{ price: { id: "p" }, current_period_end: 222 }] } });
		const older = parseSubscription({ id: "sub_1", customer: { id: "cus_1" }, status: "active", current_period_end: 111, cancel_at_period_end: true, metadata: { account_id: "not an id" }, items: { data: [{ price: { id: "p" } }] } });
		expect(newer).toMatchObject({ periodEnd: 222, customer: "cus_1", cancelAtPeriodEnd: false, priceId: "p", accountId: "a".repeat(32) });
		expect(older).toMatchObject({ periodEnd: 111, customer: "cus_1", cancelAtPeriodEnd: true, accountId: null });
	});
});

describe("the subscription over time", () => {
	it("keeps uploads open while a card is being retried, and closes them when it ends", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.status(1, "past_due");
		expect(await w.account(token)).toMatchObject({ status: "past_due", can_upload: true, can_download: true, restore_until: null });

		await w.status(1, "canceled");
		const ended = await w.account(token);
		expect(ended).toMatchObject({ status: "canceled", can_upload: false, can_download: true, restore_until: w.now + 30 * DAY });

		// A later message about the same ended subscription does not move the date.
		w.now += 5 * DAY;
		await w.event("customer.subscription.deleted", { id: "sub_1" });
		expect((await w.account(token)).restore_until).toBe(ended.restore_until);

		w.now += 26 * DAY;
		expect(await w.account(token)).toMatchObject({ can_upload: false, can_download: false });
	});

	it("opens again when the person pays again, and a late message about the old subscription cannot close it", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.status(1, "canceled");
		await w.pay(token, 2);
		expect(await w.account(token)).toMatchObject({ status: "active", can_upload: true, restore_until: null });
		await w.event("customer.subscription.deleted", { id: "sub_1" });
		expect(await w.account(token)).toMatchObject({ status: "active", can_upload: true });
		expect(await accounts()).toEqual([{ email: "ann@example.com", status: "active", plan: "monthly", customer: "cus_2", subscription: "sub_2" }]);
	});

	it("follows only the subscription it has while that one is working", async () => {
		const token = await w.subscribe("ann@example.com");
		const id = (await env.DB.prepare("SELECT id FROM accounts").first<{ id: string }>())!.id;
		// A second subscription for the same account turns up at Stripe, then ends.
		w.stripe.set("sub_2", "cus_2", "active", w.now + 30 * DAY, { accountId: id });
		await w.event("customer.subscription.created", { id: "sub_2" });
		w.stripe.set("sub_2", "cus_2", "canceled", w.now, { accountId: id });
		await w.event("customer.subscription.deleted", { id: "sub_2" });
		expect(await accounts()).toEqual([{ email: "ann@example.com", status: "active", plan: "monthly", customer: "cus_1", subscription: "sub_1" }]);
		expect((await w.account(token)).can_upload).toBe(true);
	});

	it("shows that a subscription will not renew", async () => {
		const token = await w.subscribe("ann@example.com");
		w.stripe.set("sub_1", "cus_1", "active", w.now + 10 * DAY, { cancelAtPeriodEnd: true });
		await w.event("customer.subscription.updated", { id: "sub_1" });
		expect(await w.account(token)).toMatchObject({ status: "active", ends_at_period_end: true, paid_until: w.now + 10 * DAY });
	});

	it("follows a renewal reported through an invoice", async () => {
		const token = await w.subscribe("ann@example.com");
		w.stripe.set("sub_1", "cus_1", "active", w.now + 60 * DAY);
		await w.event("invoice.paid", { id: "in_1", parent: { subscription_details: { subscription: "sub_1" } } });
		expect((await w.account(token)).paid_until).toBe(w.now + 60 * DAY);
		w.stripe.set("sub_1", "cus_1", "past_due", w.now + 60 * DAY);
		await w.event("invoice.payment_failed", { id: "in_2", subscription: "sub_1" });
		expect((await w.account(token)).status).toBe("past_due");
	});

	it("keeps a free account free, and does not sell it a subscription", async () => {
		const token = await w.signIn("tester@example.com");
		await env.DB.prepare("UPDATE accounts SET status = 'free', plan = 'free' WHERE email = 'tester@example.com'").run();
		expect(await w.account(token)).toMatchObject({ status: "free", can_upload: true, can_download: true });
		expect((await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).status).toBe(409);
		const id = (await env.DB.prepare("SELECT id FROM accounts").first<{ id: string }>())!.id;
		w.stripe.set("sub_5", "cus_5", "canceled", w.now, { accountId: id });
		await w.event("customer.subscription.deleted", { id: "sub_5" });
		expect(await w.account(token)).toMatchObject({ status: "free", plan: "free", can_upload: true });
		// A free account can store and restore like any other.
		await w.upload(token, pattern(250));
		expect((await w.call("GET", "/v1/backups/latest/content", { token })).status).toBe(200);
	});

	it("does not follow a change of address at Stripe: sign-in stays with the address that was proved", async () => {
		const token = await w.subscribe("ann@example.com", 1);
		const salt = (await w.account(token)).salt;
		await w.event("customer.updated", { id: "cus_1", email: "Bob@example.com" });
		expect((await w.account(token)).email).toBe("ann@example.com");
		// The address that was proved still signs in, to the same account and its salt.
		const again = await w.signIn("ann@example.com", "203.0.113.90");
		expect(await w.account(again)).toMatchObject({ status: "active", salt, email: "ann@example.com" });
		// The address typed at Stripe belongs to no account: proving it makes a new, empty one.
		const other = await w.signIn("Bob@example.com", "203.0.113.91");
		expect(await w.account(other)).toMatchObject({ status: "none" });
		expect((await w.account(other)).salt).not.toBe(salt);
	});

	it("ends when the customer is removed at Stripe", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.event("customer.deleted", { id: "cus_1" });
		expect(await w.account(token)).toMatchObject({ status: "canceled", can_upload: false, can_download: true });
	});
});
