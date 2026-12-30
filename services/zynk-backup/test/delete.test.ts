import { beforeEach, describe, expect, it } from "vitest";
import { World, env, freshStart, pattern } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

// "Delete my account" (Matt, 2026-12-28).
let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
});

const count = async (table: string) => (await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first<{ n: number }>())!.n;
const files = async () => (await env.BACKUPS.list()).objects.length;
const remove = (token?: string, confirm: unknown = "delete my account") => w.call("POST", "/v1/account/delete", { ...(token ? { token } : {}), json: { confirm } });

describe("delete my account", () => {
	it("removes a tester's backups, passes, invitation and account, and leaves nothing about the address", async () => {
		w.settings.INVITE_ONLY = "1";
		w.settings.BETA_SIGNUP = "1";
		const phone = await w.signIn("ann@example.com", "192.0.2.1");
		const laptop = await w.signIn("ann@example.com", "192.0.2.2");
		await w.upload(phone, pattern(900, 1));
		await w.upload(phone, pattern(1200, 2));
		// A sign-in code on its way goes too.
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		expect([await count("accounts"), await count("tokens"), await count("backups"), await count("invites"), await count("codes"), await files()]).toEqual([1, 2, 2, 1, 1, 2]);

		const r = await remove(phone);
		expect(r.status).toBe(200);
		expect(await r.json()).toEqual({ ok: true });
		expect([await count("accounts"), await count("tokens"), await count("backups"), await count("backup_parts"), await count("invites"), await count("codes"), await files()]).toEqual([0, 0, 0, 0, 0, 0, 0]);
		// Both devices are signed out by it, and Stripe was never asked anything.
		expect((await w.call("GET", "/v1/account", { token: phone })).status).toBe(401);
		expect((await w.call("GET", "/v1/account", { token: laptop })).status).toBe(401);
		expect(w.stripe.calls).toHaveLength(0);
	});

	it("lets the same address come back later, as a new account with nothing in it", async () => {
		w.settings.INVITE_ONLY = "1";
		w.settings.BETA_SIGNUP = "1";
		const first = await w.signIn("ann@example.com");
		const salt = (await w.account(first)).salt;
		await w.upload(first, pattern(900, 1));
		expect((await remove(first)).status).toBe(200);
		const again = await w.signIn("ann@example.com", "192.0.2.9");
		const a = await w.account(again);
		expect(a).toMatchObject({ email: "ann@example.com", latest: null });
		expect(a.salt).not.toBe(salt);
	});

	it("ends the subscription at Stripe before anything is removed", async () => {
		const token = await w.subscribe("ann@example.com", 1);
		await w.upload(token, pattern(900, 1));
		expect((await remove(token)).status).toBe(200);
		expect(w.stripe.calls.at(-1)).toMatchObject({ method: "DELETE", path: "/v1/subscriptions/sub_1", auth: "Bearer sk_test_stand_in" });
		expect(w.stripe.subscriptions.get("sub_1").status).toBe("canceled");
		expect([await count("accounts"), await count("backups"), await files()]).toEqual([0, 0, 0]);
		// Stripe's own message that the subscription ended arrives afterwards and changes nothing.
		expect((await w.event("customer.subscription.deleted", { id: "sub_1", customer: "cus_1" })).status).toBe(200);
		expect(await count("accounts")).toBe(0);
	});

	it("removes nothing when Stripe cannot be told to stop the payments", async () => {
		const token = await w.subscribe("ann@example.com", 1);
		await w.upload(token, pattern(900, 1));
		w.stripe.failNext = true;
		const r = await remove(token);
		expect(r.status).toBe(502);
		expect([await count("accounts"), await count("tokens"), await count("backups"), await files()]).toEqual([1, 1, 1, 1]);
		expect((await w.account(token)).status).toBe("active");
		// A second try goes through.
		expect((await remove(token)).status).toBe(200);
		expect(await count("accounts")).toBe(0);
	});

	it("goes through when the subscription had already ended at Stripe", async () => {
		const token = await w.subscribe("ann@example.com", 1);
		await w.status(1, "canceled");
		expect((await remove(token)).status).toBe(200);
		expect(await count("accounts")).toBe(0);
	});

	it("needs a signed-in device and the words themselves, and touches nobody else's account", async () => {
		const ann = await w.subscribe("ann@example.com", 1);
		const bob = await w.subscribe("bob@example.com", 2);
		await w.upload(ann, pattern(900, 1));
		const bobBackup = await w.upload(bob, pattern(700, 2));
		expect((await remove()).status).toBe(401);
		expect((await remove(ann, "yes")).status).toBe(400);
		expect((await remove(ann, undefined)).status).toBe(200);
		expect(await count("accounts")).toBe(1);
		expect((await w.account(bob)).latest.id).toBe(bobBackup);
		expect(w.stripe.subscriptions.get("sub_2").status).toBe("active");
		expect(await files()).toBe(1);
	});

	it("may be asked from the website's own page, and from no other site", async () => {
		const pre = await w.call("OPTIONS", "/v1/account/delete", { headers: { origin: "https://containai.ai" } });
		expect(pre.status).toBe(204);
		expect(pre.headers.get("access-control-allow-origin")).toBe("https://containai.ai");
		const other = await w.call("OPTIONS", "/v1/account/delete", { headers: { origin: "https://elsewhere.example" } });
		expect(other.headers.get("access-control-allow-origin")).toBeNull();
	});
});
