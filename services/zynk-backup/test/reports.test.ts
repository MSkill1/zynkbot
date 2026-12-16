import { beforeEach, describe, expect, it } from "vitest";
import { World, env, freshStart } from "./world";

let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
	w.settings.REPORT_TO = "reports@example.com";
});

const REPORT = "Zynkbot 0.9.7-beta2 on Android\n[10:01:02] [WakeWordService] State: LOADING to LISTENING\nIt did not answer.";
const from = (ip: string) => ({ "cf-connecting-ip": ip });

describe("a problem report sent from the app", () => {
	it("is passed on by email, with the sender's address as the reply-to, and kept nowhere", async () => {
		const r = await w.call("POST", "/v1/report", { json: { report: REPORT, contact: " Ann@Example.com " }, headers: from("192.0.2.1") });
		expect(r.status).toBe(200);
		expect(w.emails).toHaveLength(1);
		const mail = w.emails[0]!;
		expect(mail.to).toBe("reports@example.com");
		expect(mail.replyTo).toBe("ann@example.com");
		expect(mail.text).toContain(REPORT);
		expect(mail.text).toContain("use Reply");
		// Nothing of it is in a subject line, which shows on a lock screen.
		expect(mail.subject).toBe("A Zynkbot problem report");
		// Kept nowhere: no table holds the report or the address, and no file is stored.
		const tables = (await env.DB.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_cf_%' AND name NOT LIKE 'd1_%'").all<{ name: string }>()).results;
		for (const t of tables) {
			const rows = (await env.DB.prepare(`SELECT * FROM ${t.name}`).all()).results;
			const all = JSON.stringify(rows);
			expect(all).not.toContain("ann@example.com");
			expect(all).not.toContain("WakeWordService");
			expect(all).not.toContain("192.0.2.1");
		}
		expect((await env.BACKUPS.list()).objects).toHaveLength(0);
	});

	it("needs no address, and says so to the one who reads it", async () => {
		const r = await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.2") });
		expect(r.status).toBe(200);
		expect(w.emails[0]!.replyTo).toBeUndefined();
		expect(w.emails[0]!.text).toContain("gave no address");
	});

	it("is titled as a security report when the sender checked that box, and only then", async () => {
		const marked = await w.call("POST", "/v1/report", { json: { report: REPORT, security: true }, headers: from("192.0.2.20") });
		expect(marked.status).toBe(200);
		// One of two fixed titles: still nothing of the report in it.
		expect(w.emails[0]!.subject).toBe("A Zynkbot security report");
		expect(w.emails[0]!.text.startsWith("The sender marked this as a security problem.\n")).toBe(true);
		expect(w.emails[0]!.text).toContain("gave no address");
		expect(w.emails[0]!.text).toContain(REPORT);
		// Anything but the app's own `true` is an ordinary report: the word in the text of a report changes nothing.
		const others = ["true", 1, "yes", null, false, {}];
		for (let i = 0; i < others.length; i++) {
			const r = await w.call("POST", "/v1/report", { json: { report: REPORT + "\nThis is a security problem.", security: others[i] }, headers: from(`192.0.2.${30 + i}`) });
			expect(r.status).toBe(200);
		}
		expect(w.emails).toHaveLength(7);
		for (const mail of w.emails.slice(1)) {
			expect(mail.subject).toBe("A Zynkbot problem report");
			expect(mail.text).not.toContain("The sender marked this");
		}
	});

	it("refuses an empty report, a mistyped address and one far too large, and sends nothing", async () => {
		const h = from("192.0.2.3");
		expect((await w.call("POST", "/v1/report", { json: { report: "   " }, headers: h })).status).toBe(400);
		expect((await w.call("POST", "/v1/report", { json: { contact: "ann@example.com" }, headers: h })).status).toBe(400);
		const bad = await w.call("POST", "/v1/report", { json: { report: REPORT, contact: "ann at example" }, headers: h });
		expect(bad.status).toBe(400);
		expect(((await bad.json()) as { error: string }).error).toBe("bad_email");
		expect((await w.call("POST", "/v1/report", { json: { report: "x".repeat(300_001) }, headers: from("192.0.2.4") })).status).toBe(413);
		expect((await w.call("POST", "/v1/report", { json: { report: "x".repeat(700_000) }, headers: from("192.0.2.5") })).status).toBe(413);
		expect(w.emails).toHaveLength(0);
	});

	it("takes five an hour from one place, and a day's limit for everyone", async () => {
		for (let i = 0; i < 5; i++) expect((await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.6") })).status).toBe(200);
		expect((await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.6") })).status).toBe(429);
		expect((await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.7") })).status).toBe(200);
		w.now += 3600;
		expect((await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.6") })).status).toBe(200);

		w.settings.MAX_REPORTS_PER_DAY = "8";
		expect((await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.8") })).status).toBe(200);
		const full = await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.9") });
		expect(full.status).toBe(503);
		expect(w.emails).toHaveLength(8);
	});

	it("is closed while no address is set to receive them, and says what to do instead", async () => {
		delete w.settings.REPORT_TO;
		const r = await w.call("POST", "/v1/report", { json: { report: REPORT }, headers: from("192.0.2.10") });
		expect(r.status).toBe(503);
		expect(((await r.json()) as { message: string }).message).toContain("Save the report as a file");
		expect(w.emails).toHaveLength(0);
	});

	it("says so plainly when the email could not be sent, and puts neither report nor address in the error", async () => {
		w.deps.sendEmail = async () => {
			throw new Error("email refused with status 500");
		};
		const r = await w.call("POST", "/v1/report", { json: { report: REPORT, contact: "ann@example.com" }, headers: from("192.0.2.11") });
		expect(r.status).toBe(502);
		const text = JSON.stringify(await r.json());
		expect(text).toContain("could not be passed on");
		expect(text).not.toContain("ann@example.com");
		expect(text).not.toContain("WakeWordService");
	});
});
