import { beforeEach, describe, expect, it } from "vitest";
import { DAY, World, env, freshStart } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

// The reviewer's sign-in: one address whose code is always the same, and no email.
const REVIEWER = "reviewer@example.com";
const CODE = "40718263";

let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
	w.settings.REVIEW_EMAIL = REVIEWER;
	w.settings.REVIEW_CODE = CODE;
});

const start = (email: string) => w.call("POST", "/v1/signin/start", { json: { email } });
const verify = (email: string, code: string) => w.call("POST", "/v1/signin/verify", { json: { email, code } });
const count = async (table: string) => (await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first<{ n: number }>())!.n;

describe("the reviewer's sign-in", () => {
	it("signs in with the fixed code, with no email sent and no code kept", async () => {
		expect((await start(REVIEWER)).status).toBe(200);
		expect(w.emails).toHaveLength(0);
		expect(await count("codes")).toBe(0);
		const r = await verify(REVIEWER, CODE);
		expect(r.status).toBe(200);
		const got = (await r.json()) as any;
		expect(got.token).toMatch(/^[A-Za-z0-9_-]{43}$/);
		expect(got.account).toMatchObject({ email: REVIEWER, status: "free", can_upload: true });
	});

	it("works again and again, days apart, however the address and the code are typed", async () => {
		for (let i = 0; i < 3; i++) {
			expect((await start(` ${REVIEWER.toUpperCase()} `)).status).toBe(200);
			expect((await verify(REVIEWER, "4071 8263")).status).toBe(200);
			w.now += 3 * DAY;
		}
		expect(w.emails).toHaveLength(0);
		expect(await count("accounts")).toBe(1);
	});

	it("gets in while the service is by invitation and the beta door is shut, without an invitation", async () => {
		w.settings.INVITE_ONLY = "1";
		w.settings.BETA_SIGNUP = "0";
		expect((await start(REVIEWER)).status).toBe(200);
		const got = (await (await verify(REVIEWER, CODE)).json()) as any;
		expect(got.account).toMatchObject({ status: "free", can_upload: true });
		// Nobody else gets in on its coat-tails.
		expect((await start("stranger@example.com")).status).toBe(403);
	});

	it("refuses a wrong code", async () => {
		await start(REVIEWER);
		const r = await verify(REVIEWER, "40718264");
		expect(r.status).toBe(400);
		expect(((await r.json()) as any).error).toBe("bad_code");
		expect(await count("accounts")).toBe(0);
	});

	it("allows forty tries a day, right or wrong, and then refuses even the right code until the next day", async () => {
		for (let i = 0; i < 40; i++) {
			// Each try from another place, so the limit on one caller is not what stops them.
			const r = await w.call("POST", "/v1/signin/verify", { json: { email: REVIEWER, code: "00000000" }, headers: { "cf-connecting-ip": `198.51.100.${i + 1}` } });
			expect(r.status).toBe(400);
		}
		const shut = await w.call("POST", "/v1/signin/verify", { json: { email: REVIEWER, code: CODE }, headers: { "cf-connecting-ip": "203.0.113.9" } });
		expect(shut.status).toBe(400);
		w.now += DAY;
		const open = await w.call("POST", "/v1/signin/verify", { json: { email: REVIEWER, code: CODE }, headers: { "cf-connecting-ip": "203.0.113.9" } });
		expect(open.status).toBe(200);
	});

	it("does not let the fixed code open any other address", async () => {
		expect((await start("ann@example.com")).status).toBe(200);
		expect(w.emails).toHaveLength(1);
		expect(w.lastCode().replace(" ", "")).not.toBe(CODE);
		expect((await verify("ann@example.com", CODE)).status).toBe(400);
	});

	it("is an account like any other: it sees only its own backups", async () => {
		const other = await w.signIn("ann@example.com");
		await verify(REVIEWER, CODE);
		const token = ((await (await verify(REVIEWER, CODE)).json()) as any).token;
		const mine = (await (await w.call("GET", "/v1/backups", { token })).json()) as any;
		expect(mine.backups).toEqual([]);
		expect(token).not.toBe(other);
	});

	it("does not exist when the two settings are missing, or when the code is not eight digits", async () => {
		for (const settings of [{ REVIEW_EMAIL: undefined, REVIEW_CODE: undefined }, { REVIEW_EMAIL: REVIEWER, REVIEW_CODE: undefined }, { REVIEW_EMAIL: REVIEWER, REVIEW_CODE: "1234" }, { REVIEW_EMAIL: REVIEWER, REVIEW_CODE: "abcdefgh" }]) {
			await freshStart();
			w = new World();
			Object.assign(w.settings, settings);
			// The address is then treated like anyone's: a code goes out by email, and the fixed one opens nothing.
			expect((await start(REVIEWER)).status).toBe(200);
			expect(w.emails).toHaveLength(1);
			expect((await verify(REVIEWER, CODE)).status).toBe(400);
			expect((await verify(REVIEWER, "1234")).status).toBe(400);
		}
	});
});
