import { beforeEach, describe, expect, it } from "vitest";
import { cleanup } from "../src/cleanup";
import { DAY, World, env, freshStart, pattern } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
});

const count = async (table: string) => (await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first<{ n: number }>())!.n;

describe("the daily tidy-up", () => {
	it("clears what has run out and leaves the rest", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		expect(await count("codes")).toBe(1);
		expect(await count("limits")).toBeGreaterThan(0);
		expect(await count("stripe_events")).toBe(1);

		// An hour later nothing has run out except the code.
		w.now += 3600;
		await cleanup(w.env, w.now);
		expect(await count("codes")).toBe(0);
		expect(await count("stripe_events")).toBe(1);

		w.now += 40 * DAY;
		await cleanup(w.env, w.now);
		expect(await count("limits")).toBe(0);
		expect(await count("stripe_events")).toBe(0);
		// The account and its pass are untouched.
		expect((await w.call("GET", "/v1/account", { token })).status).toBe(200);
	});

	it("lets a pass run out when no device has used it for a year, and never one in use", async () => {
		const idle = await w.subscribe("idle@example.com", 1);
		const used = await w.subscribe("used@example.com", 2);
		for (let month = 0; month < 12; month++) {
			w.now += 30 * DAY;
			expect((await w.call("GET", "/v1/account", { token: used })).status).toBe(200);
			await cleanup(w.env, w.now);
		}
		// 360 days: both still work.
		expect((await w.call("GET", "/v1/account", { token: idle })).status).toBe(200);
		// That look counted as use, so the year starts again for it.
		w.now += 364 * DAY;
		await cleanup(w.env, w.now);
		expect((await w.call("GET", "/v1/account", { token: used })).status).toBe(200);
		w.now += 2 * DAY;
		await cleanup(w.env, w.now);
		expect((await w.call("GET", "/v1/account", { token: idle })).status).toBe(401);
		expect((await w.call("GET", "/v1/account", { token: used })).status).toBe(200);
		// The account itself and what it holds are untouched: signing in again gives a new pass.
		expect(await count("accounts")).toBe(2);
		expect((await w.call("GET", "/v1/account", { token: await w.signIn("idle@example.com") })).status).toBe(200);
	});

	it("forgets an address that was proved but never paid, after thirty days, and no other", async () => {
		const looked = await w.signIn("looked@example.com", "203.0.113.20");
		const paying = await w.subscribe("paying@example.com", 1);
		const ended = await w.subscribe("ended@example.com", 2);
		await w.status(2, "canceled");
		w.now += 29 * DAY;
		await cleanup(w.env, w.now);
		expect(await count("accounts")).toBe(3);
		w.now += 2 * DAY;
		await cleanup(w.env, w.now);
		const left = (await env.DB.prepare("SELECT email FROM accounts ORDER BY email").all<{ email: string }>()).results.map((r) => r.email);
		expect(left).toEqual(["ended@example.com", "paying@example.com"]);
		expect((await w.call("GET", "/v1/account", { token: looked })).status).toBe(401);
		expect((await w.call("GET", "/v1/account", { token: paying })).status).toBe(200);
		expect((await w.call("GET", "/v1/account", { token: ended })).status).toBe(200);
	});

	it("gives up uploads left unfinished for a day, and nothing finished", async () => {
		const token = await w.subscribe("ann@example.com");
		const finished = await w.upload(token, pattern(700, 4));
		const open = (await (await w.call("POST", "/v1/backups", { token, json: { size: 6_000_000, kdf: "raw" } })).json()) as any;
		await w.call("PUT", `/v1/backups/${open.id}/parts/1`, { token, body: pattern(5_242_880, 6) });

		w.now += DAY - 60;
		expect((await cleanup(w.env, w.now)).uploads_given_up).toBe(0);
		w.now += 120;
		expect((await cleanup(w.env, w.now)).uploads_given_up).toBe(1);
		expect(await count("backup_parts")).toBe(0);
		expect((await w.call("PUT", `/v1/backups/${open.id}/parts/2`, { token, body: pattern(757_120) })).status).toBe(404);
		expect((await w.account(token)).latest.id).toBe(finished);
		expect((await env.BACKUPS.list()).objects.length).toBe(1);
	});

	it("never removes an account while removing is switched off", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.upload(token, pattern(700, 4));
		await w.status(1, "canceled");
		w.now += 400 * DAY;
		expect((await cleanup(w.env, w.now)).accounts_removed).toBe(0);
		expect(await count("accounts")).toBe(1);
		expect((await env.BACKUPS.list()).objects.length).toBe(1);
	});

	it("when switched on, removes only accounts that ended long enough ago", async () => {
		w.settings.DELETE_ENABLED = "1";
		const ended = await w.subscribe("ended@example.com", 1);
		const paying = await w.subscribe("paying@example.com", 2);
		const retrying = await w.subscribe("retrying@example.com", 3);
		const recent = await w.subscribe("recent@example.com", 4);
		const back = await w.subscribe("back@example.com", 5);
		const tester = await w.signIn("tester@example.com", "203.0.113.30");
		await env.DB.prepare("UPDATE accounts SET status = 'free', plan = 'free' WHERE email = 'tester@example.com'").run();
		for (const [i, t] of [ended, paying, retrying, recent, back, tester].entries()) await w.upload(t, pattern(300 + i, 20 + i));

		await w.status(1, "canceled");
		await w.status(3, "past_due");
		await w.status(5, "canceled");
		// Thirty days of restoring, then thirty more before anything is removed.
		w.now += 59 * DAY;
		expect((await cleanup(w.env, w.now)).accounts_removed).toBe(0);
		await w.status(4, "canceled");
		await w.status(5, "active");
		w.now += 2 * DAY;
		const report = await cleanup(w.env, w.now);
		expect(report.accounts_removed).toBe(1);

		const left = (await env.DB.prepare("SELECT email FROM accounts ORDER BY email").all<{ email: string }>()).results.map((r) => r.email);
		expect(left).toEqual(["back@example.com", "paying@example.com", "recent@example.com", "retrying@example.com", "tester@example.com"]);
		// The removed account's file and pass are gone; everyone else's are there.
		expect((await env.BACKUPS.list()).objects.length).toBe(5);
		expect((await w.call("GET", "/v1/account", { token: ended })).status).toBe(401);
		for (const t of [paying, retrying, recent, back, tester]) expect((await w.call("GET", "/v1/backups/latest/content", { token: t })).status).toBe(200);
	});
});

describe("the edges of the service", () => {
	it("answers plainly at addresses that do not exist and for methods it does not take", async () => {
		const token = await w.subscribe("ann@example.com");
		for (const [method, path] of [["GET", "/"], ["GET", "/v1/nothing"], ["GET", "/v1/checkout"], ["DELETE", "/v1/account"], ["GET", "/v1/backups/not-an-id/content"], ["POST", "/v1/claim"], ["GET", "/v1/accounts"]] as const) {
			const r = await w.call(method, path, { token });
			expect(r.status).toBe(404);
			expect(((await r.json()) as any).error).toBe("not_found");
		}
		expect(await (await w.call("GET", "/v1/health")).json()).toEqual({ ok: true });
	});

	it("refuses a request body far larger than any it expects", async () => {
		const r = await w.call("POST", "/v1/signin/start", { body: JSON.stringify({ email: "a@example.com", pad: "x".repeat(20_000) }) });
		expect(r.status).toBe(413);
	});

	it("never repeats an address, a pass or a code in an error", async () => {
		const token = await w.subscribe("ann@example.com");
		const answers: string[] = [];
		answers.push(await (await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: "99999999" } })).text());
		answers.push(await (await w.call("GET", "/v1/account", { token: token + "x" })).text());
		answers.push(await (await w.call("POST", "/v1/checkout", { token, json: { plan: "monthly" } })).text());
		for (const a of answers) {
			expect(a).not.toContain("ann@example.com");
			expect(a).not.toContain(token);
			expect(a).not.toContain("99999999");
		}
	});
});
