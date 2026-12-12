import { beforeEach, describe, expect, it } from "vitest";
import { World, env, freshStart } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

// Before the service opens to everyone: INVITE_ONLY = "1".
let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
});

const invite = (email: string) => env.DB.prepare("INSERT INTO invites (email, created_at) VALUES (?, 0)").bind(email).run();
const start = (email: string) => w.call("POST", "/v1/signin/start", { json: { email } });

describe("before the service opens", () => {
	it("turns away an address that was not invited, and sends it nothing", async () => {
		w.settings.INVITE_ONLY = "1";
		const r = await start("stranger@example.com");
		expect(r.status).toBe(403);
		expect((await r.json()) as any).toMatchObject({ error: "not_open", message: "Zynk Backup is not open yet. It opens with Zynkbot version 1.0." });
		expect(w.emails).toHaveLength(0);
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM codes").first<{ n: number }>())!.n).toBe(0);
	});

	it("lets an invited address in, and its account is free: it can store without paying", async () => {
		w.settings.INVITE_ONLY = "1";
		await invite("ann@example.com");
		// However the address is typed.
		expect((await start(" Ann@Example.com ")).status).toBe(200);
		expect(w.emails.at(-1)!.to).toBe("ann@example.com");
		const r = await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: w.lastCode() } });
		expect(r.status).toBe(200);
		const got = (await r.json()) as any;
		expect(got.account).toMatchObject({ email: "ann@example.com", status: "free", can_upload: true });
		// Signing in a second time changes nothing.
		expect((await start("ann@example.com")).status).toBe(200);
		const again = (await (await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: w.lastCode() } })).json()) as any;
		expect(again.account.status).toBe("free");
	});

	it("still lets in someone who has an account already, and leaves a paid account paid", async () => {
		// Paid while the service was open (or by the owner, in a trial).
		await w.subscribe("paid@example.com");
		w.settings.INVITE_ONLY = "1";
		await invite("paid@example.com");
		expect((await start("paid@example.com")).status).toBe(200);
		const got = (await (await w.call("POST", "/v1/signin/verify", { json: { email: "paid@example.com", code: w.lastCode() } })).json()) as any;
		expect(got.account.status).toBe("active");
		// And one with an account who is not on the list.
		await env.DB.prepare("DELETE FROM invites").run();
		expect((await start("paid@example.com")).status).toBe(200);
	});

	it("is the open service again once the switch is off: anyone may ask, and nobody is free by invitation", async () => {
		await invite("ann@example.com");
		expect((await start("stranger@example.com")).status).toBe(200);
		expect((await start("ann@example.com")).status).toBe(200);
		const got = (await (await w.call("POST", "/v1/signin/verify", { json: { email: "ann@example.com", code: w.lastCode() } })).json()) as any;
		expect(got.account.status).toBe("none");
	});
});
