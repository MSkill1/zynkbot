import { beforeEach, describe, expect, it } from "vitest";
import { callerNet } from "../src/accounts";
import { randomCode, sha256Hex } from "../src/util";
import { DAY, World, env, freshStart } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
});

const codeIn = (w: World): string => w.lastCode();

describe("signing in on a new device", () => {
	it("sends a code to the address and trades it for a pass", async () => {
		const first = await w.subscribe("ann@example.com");
		const asked = await w.call("POST", "/v1/signin/start", { json: { email: " ANN@example.com" } });
		expect(asked.status).toBe(200);
		expect(w.emails.at(-1)!.to).toBe("ann@example.com");
		// The code is not in the subject line, which shows on a lock screen.
		expect(w.emails.at(-1)!.subject).not.toMatch(/\d/);

		const code = codeIn(w);
		const r = await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code } });
		expect(r.status).toBe(200);
		const got = (await r.json()) as any;
		expect(got.token).toMatch(/^[A-Za-z0-9_-]{43}$/);
		expect(got.token).not.toBe(first);
		expect(got.account).toMatchObject({ email: "ann@example.com", status: "active", can_upload: true });
		// Both devices are signed in to the one account, with the one salt.
		expect((await w.account(got.token)).salt).toBe((await w.account(first)).salt);
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM accounts").first<{ n: number }>())!.n).toBe(1);
		// A code works once.
		expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code } })).status).toBe(400);
		// The pass itself is not stored, only its hash.
		const hashes = (await env.DB.prepare("SELECT hash FROM tokens").all<{ hash: string }>()).results.map((x) => x.hash);
		expect(hashes).not.toContain(got.token);
		expect(hashes).toContain(await sha256Hex(got.token));
	});

	it("treats a customer's address and a stranger's exactly alike", async () => {
		await w.subscribe("ann@example.com");
		w.emails = [];
		const known = await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" }, headers: { "cf-connecting-ip": "203.0.113.1" } });
		const unknown = await w.call("POST", "/v1/signin/start", { json: { email: "nobody@example.com" }, headers: { "cf-connecting-ip": "203.0.113.2" } });
		expect(unknown.status).toBe(known.status);
		expect(await unknown.text()).toBe(await known.text());
		// Both get a code; neither answer says whether the address has an account.
		expect(w.emails.map((e) => e.to)).toEqual(["ann@example.com", "nobody@example.com"]);
		expect(w.emails[0]!.subject).toBe(w.emails[1]!.subject);
	});

	it("makes an account the first time an address is proved, with nothing in it and nothing paid", async () => {
		const token = await w.signIn("new@example.com");
		const a = await w.account(token);
		expect(a).toMatchObject({ email: "new@example.com", status: "none", plan: null, can_upload: false, can_download: false, latest: null });
		expect(a.salt).toMatch(/^[a-f0-9]{64}$/);
		// Nothing can be stored until there is a subscription.
		expect((await w.call("POST", "/v1/backups", { token, json: { size: 100, kdf: "raw" } })).status).toBe(402);
		// Signing in again is the same account, not a second one.
		const again = await w.signIn("new@example.com");
		expect((await w.account(again)).salt).toBe(a.salt);
		// Each account has its own salt.
		const other = await w.signIn("other@example.com", "203.0.113.3");
		expect((await w.account(other)).salt).not.toBe(a.salt);
	});

	it("says so when the email could not be sent, and leaves no code behind", async () => {
		w.deps.sendEmail = async () => {
			throw new Error("email refused with status 500");
		};
		const r = await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		expect(r.status).toBe(502);
		expect(((await r.json()) as any).error).toBe("email_not_sent");
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM codes").first<{ n: number }>())!.n).toBe(0);
	});

	it("stops sending for the day when the whole service has sent too many", async () => {
		w.settings.MAX_CODES_PER_DAY = "2";
		for (let i = 0; i < 2; i++) expect((await w.call("POST", "/v1/signin/start", { json: { email: `p${i}@example.com` } })).status).toBe(200);
		const r = await w.call("POST", "/v1/signin/start", { json: { email: "p2@example.com" } });
		expect(r.status).toBe(503);
		expect(w.emails.length).toBe(2);
	});

	it("does not keep the code itself", async () => {
		await w.subscribe("ann@example.com");
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		const row = await env.DB.prepare("SELECT mac FROM codes WHERE email = 'ann@example.com'").first<{ mac: string }>();
		expect(row!.mac).toMatch(/^[a-f0-9]{64}$/);
		expect(row!.mac).not.toContain(codeIn(w).replace(" ", ""));
	});

	it("refuses a wrong code, and after five tries the right one too", async () => {
		await w.subscribe("ann@example.com");
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		const right = codeIn(w).replace(" ", "");
		const wrong = right === "00000000" ? "00000001" : "00000000";
		for (let i = 0; i < 5; i++) {
			const r = await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: wrong } });
			expect(r.status).toBe(400);
			expect(((await r.json()) as any).error).toBe("bad_code");
		}
		expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: right } })).status).toBe(400);
	});

	it("lets a code run out after ten minutes", async () => {
		await w.subscribe("ann@example.com");
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		const code = codeIn(w);
		w.now += 601;
		expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code } })).status).toBe(400);
	});

	it("makes an older code useless when a newer one is sent", async () => {
		await w.subscribe("ann@example.com");
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		const older = codeIn(w);
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		const newer = codeIn(w);
		if (older !== newer) expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: older } })).status).toBe(400);
		expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: newer } })).status).toBe(200);
	});

	it("sends at most three codes in fifteen minutes and ten in a day", async () => {
		for (let i = 0; i < 3; i++) expect((await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } })).status).toBe(200);
		expect((await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } })).status).toBe(429);
		expect(w.emails.length).toBe(3);
		// The next day, each request comes from a different place, so only the address's own count applies.
		const dayStart = Math.floor(w.now / DAY) * DAY + DAY;
		w.emails = [];
		let sent = 0;
		let refused = 0;
		for (let i = 0; i < 16; i++) {
			w.now = dayStart + i * 901;
			const r = await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" }, headers: { "cf-connecting-ip": `198.51.100.${i}` } });
			if (r.status === 200) sent++;
			else refused++;
		}
		expect(sent).toBe(10);
		expect(refused).toBe(6);
		expect(w.emails.length).toBe(10);
	});

	it("limits one caller asking about many addresses", async () => {
		for (let i = 0; i < 10; i++) expect((await w.call("POST", "/v1/signin/start", { json: { email: `p${i}@example.com` } })).status).toBe(200);
		expect((await w.call("POST", "/v1/signin/start", { json: { email: "p10@example.com" } })).status).toBe(429);
		// Someone else is not held back by it.
		expect((await w.call("POST", "/v1/signin/start", { json: { email: "p11@example.com" }, headers: { "cf-connecting-ip": "203.0.113.9" } })).status).toBe(200);
	});

	it("counts a caller on IPv6 by the range its line holds, not by each address in it", async () => {
		const from = (n: number) => ({ "cf-connecting-ip": `2001:db8:12:3400::${n.toString(16)}` });
		for (let i = 0; i < 10; i++) expect((await w.call("POST", "/v1/signin/start", { json: { email: `q${i}@example.com` }, headers: from(i + 1) })).status).toBe(200);
		expect((await w.call("POST", "/v1/signin/start", { json: { email: "q10@example.com" }, headers: from(99) })).status).toBe(429);
		// The line next door is someone else.
		expect((await w.call("POST", "/v1/signin/start", { json: { email: "q11@example.com" }, headers: { "cf-connecting-ip": "2001:db8:12:3401::1" } })).status).toBe(200);
	});

	it("reads the range out of an address however it is written", () => {
		expect(callerNet("203.0.113.7")).toBe("203.0.113.7");
		expect(callerNet("unknown")).toBe("unknown");
		for (const a of ["2001:db8:12:3400:1:2:3:4", "2001:DB8:0012:3400::9", "2001:db8:12:3400:ffff:ffff:ffff:ffff", "2001:db8:12:3400::"]) {
			expect(callerNet(a)).toBe("2001:db8:12:3400::/64");
		}
		expect(callerNet("2001:db8::1")).toBe("2001:db8:0:0::/64");
		expect(callerNet("::1")).toBe("0:0:0:0::/64");
		expect(callerNet("fe80::1%eth0")).toBe("fe80:0:0:0::/64");
		expect(callerNet("::ffff:203.0.113.7")).toBe("203.0.113.7");
	});

	it("gives a fresh five tries with each new code, and no more than that", async () => {
		await w.signIn("ann@example.com");
		w.now += 1000;
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		const first = codeIn(w).replace(" ", "");
		const wrong = first === "00000000" ? "00000001" : "00000000";
		for (let i = 0; i < 5; i++) await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: wrong } });
		expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: first } })).status).toBe(400);
		// A new code is asked for; it works, and the person is not shut out by the earlier wrong tries.
		await w.call("POST", "/v1/signin/start", { json: { email: "ann@example.com" } });
		expect((await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: codeIn(w) } })).status).toBe(200);
	});

	it("refuses what is not an address", async () => {
		for (const email of ["", "ann", "ann@", "@example.com", "a b@example.com", 7, null]) {
			const r = await w.call("POST", "/v1/signin/start", { json: { email } });
			expect(r.status).toBe(400);
		}
		expect(w.emails.length).toBe(0);
	});

	it("makes codes of eight digits, zeros included", () => {
		for (let i = 0; i < 200; i++) expect(randomCode()).toMatch(/^\d{8}$/);
	});
});

describe("passes", () => {
	it("are needed for everything about an account", async () => {
		for (const [method, path] of [["GET", "/v1/account"], ["POST", "/v1/checkout"], ["GET", "/v1/backups"], ["POST", "/v1/backups"], ["POST", "/v1/portal"], ["GET", "/v1/backups/latest/content"], ["POST", "/v1/signout"]] as const) {
			const none = await w.call(method, path);
			expect(none.status).toBe(401);
			expect(((await none.json()) as any).error).toBe("signed_out");
			expect((await w.call(method, path, { token: "x".repeat(43) })).status).toBe(401);
		}
	});

	it("stop working when the device signs out, and all at once when asked", async () => {
		const first = await w.subscribe("ann@example.com");
		const second = await w.signIn("ann@example.com", "203.0.113.11");

		expect((await w.call("POST", "/v1/signout", { token: second })).status).toBe(200);
		expect((await w.call("GET", "/v1/account", { token: second })).status).toBe(401);
		expect((await w.call("GET", "/v1/account", { token: first })).status).toBe(200);

		const third = await w.signIn("ann@example.com", "203.0.113.12");
		expect((await w.call("POST", "/v1/signout-all", { token: third })).status).toBe(200);
		expect((await w.call("GET", "/v1/account", { token: first })).status).toBe(401);
		expect((await w.call("GET", "/v1/account", { token: third })).status).toBe(401);
		// Signing out loses nothing: the account and its subscription are there at the next sign-in.
		w.now += 1000;
		expect(await w.account(await w.signIn("ann@example.com", "203.0.113.13"))).toMatchObject({ status: "active" });
	});

	it("are kept to the newest twenty for an account", async () => {
		await w.subscribe("ann@example.com");
		const id = (await env.DB.prepare("SELECT id FROM accounts").first<{ id: string }>())!.id;
		const { issueToken } = await import("../src/accounts");
		const made: string[] = [];
		for (let i = 0; i < 25; i++) made.push(await issueToken(w.env, id, w.now + i));
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM tokens").first<{ n: number }>())!.n).toBe(20);
		expect((await w.call("GET", "/v1/account", { token: made[24]! })).status).toBe(200);
		expect((await w.call("GET", "/v1/account", { token: made[5]! })).status).toBe(200);
		expect((await w.call("GET", "/v1/account", { token: made[0]! })).status).toBe(401);
	});

	it("note when they were last used, at most once an hour", async () => {
		const token = await w.subscribe("ann@example.com");
		await w.account(token);
		const at = async () => (await env.DB.prepare("SELECT last_used_at FROM tokens").first<{ last_used_at: number | null }>())!.last_used_at;
		expect(await at()).toBe(w.now);
		const first = w.now;
		w.now += 60;
		await w.account(token);
		expect(await at()).toBe(first);
		w.now += 3600;
		await w.account(token);
		expect(await at()).toBe(w.now);
	});
});
