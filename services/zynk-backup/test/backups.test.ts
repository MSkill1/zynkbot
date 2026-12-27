import { beforeEach, describe, expect, it } from "vitest";
import { keepSet } from "../src/backups";
import { DAY, World, env, freshStart, pattern } from "./world";

/* eslint-disable @typescript-eslint/no-explicit-any */

const PART = 5_242_880;
const WEEK = 7 * DAY;

let w: World;
beforeEach(async () => {
	await freshStart();
	w = new World();
});

async function bytesOf(r: Response): Promise<Uint8Array> {
	return new Uint8Array(await r.arrayBuffer());
}

function same(a: Uint8Array, b: Uint8Array): boolean {
	if (a.byteLength !== b.byteLength) return false;
	for (let i = 0; i < a.byteLength; i++) if (a[i] !== b[i]) return false;
	return true;
}

describe("storing a backup", () => {
	it("takes a small backup in one part and gives back the same bytes", async () => {
		const token = await w.subscribe("ann@example.com");
		const file = pattern(1000);
		const begun = await w.call("POST", "/v1/backups", { token, json: { size: 1000, kdf: "argon2id-v2", sha256: "ab".repeat(32) } });
		expect(begun.status).toBe(201);
		const plan = (await begun.json()) as any;
		expect(plan).toMatchObject({ parts: 1, part_bytes: PART });
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: file })).status).toBe(200);
		// Not there for restoring until it is complete.
		expect((await w.call("GET", "/v1/backups/latest/content", { token })).status).toBe(404);
		const done = await w.call("POST", `/v1/backups/${plan.id}/complete`, { token });
		expect(done.status).toBe(200);
		expect(await done.json()).toMatchObject({ id: plan.id, size: 1000, kdf: "argon2id-v2", sha256: "ab".repeat(32), created_at: w.now });

		const back = await w.call("GET", "/v1/backups/latest/content", { token });
		expect(back.status).toBe(200);
		expect(back.headers.get("x-zynk-backup-id")).toBe(plan.id);
		expect(back.headers.get("x-zynk-size")).toBe("1000");
		expect(back.headers.get("x-zynk-kdf")).toBe("argon2id-v2");
		expect(back.headers.get("x-zynk-sha256")).toBe("ab".repeat(32));
		expect(back.headers.get("cache-control")).toBe("no-store");
		expect(same(await bytesOf(back), file)).toBe(true);
		expect(same(await bytesOf(await w.call("GET", `/v1/backups/${plan.id}/content`, { token })), file)).toBe(true);
		expect((await w.account(token)).latest).toMatchObject({ id: plan.id, size: 1000 });
	});

	it("takes a larger backup in parts, in any order, and joins them in the right order", async () => {
		const token = await w.subscribe("ann@example.com");
		const file = pattern(PART * 2 + 777, 5);
		const plan = (await (await w.call("POST", "/v1/backups", { token, json: { size: file.byteLength, kdf: "raw" } })).json()) as any;
		expect(plan.parts).toBe(3);
		for (const n of [3, 1, 2]) {
			const part = file.slice((n - 1) * PART, n * PART);
			expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/${n}`, { token, body: part })).status).toBe(200);
		}
		expect((await w.call("POST", `/v1/backups/${plan.id}/complete`, { token })).status).toBe(200);
		expect(same(await bytesOf(await w.call("GET", "/v1/backups/latest/content", { token })), file)).toBe(true);
	});

	it("lets a part be sent again, and completing be asked twice", async () => {
		const token = await w.subscribe("ann@example.com");
		const file = pattern(PART + 10, 9);
		const plan = (await (await w.call("POST", "/v1/backups", { token, json: { size: file.byteLength, kdf: "raw" } })).json()) as any;
		// The first try at part 1 carried the wrong bytes; the retry carries the right ones.
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: pattern(PART, 1234) })).status).toBe(200);
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: file.slice(0, PART) })).status).toBe(200);
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/2`, { token, body: file.slice(PART) })).status).toBe(200);
		const once = await w.call("POST", `/v1/backups/${plan.id}/complete`, { token });
		const twice = await w.call("POST", `/v1/backups/${plan.id}/complete`, { token });
		expect(once.status).toBe(200);
		expect(twice.status).toBe(200);
		expect(await twice.json()).toEqual(await once.json());
		expect(same(await bytesOf(await w.call("GET", "/v1/backups/latest/content", { token })), file)).toBe(true);
		// A finished backup takes no more parts.
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: file.slice(0, PART) })).status).toBe(409);
	});

	it("refuses a part of the wrong size, a part that is not in the plan, and completing with parts missing", async () => {
		const token = await w.subscribe("ann@example.com");
		const file = pattern(PART + 500, 3);
		const plan = (await (await w.call("POST", "/v1/backups", { token, json: { size: file.byteLength, kdf: "raw" } })).json()) as any;
		const short = await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: file.slice(0, PART - 1) });
		expect(short.status).toBe(400);
		expect(await short.json()).toMatchObject({ error: "wrong_size", expected: PART });
		const long = await w.call("PUT", `/v1/backups/${plan.id}/parts/2`, { token, body: pattern(501) });
		expect(long.status).toBe(400);
		expect(await long.json()).toMatchObject({ error: "wrong_size", expected: 500 });
		// A part that does not say how large it is gets no further.
		const unstated = await w.call("PUT", `/v1/backups/${plan.id}/parts/2`, { token, body: new Blob([file.slice(PART)]) });
		expect(unstated.status).toBe(411);
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/3`, { token, body: pattern(10) })).status).toBe(400);
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/0`, { token, body: pattern(10) })).status).toBe(400);
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/2`, { token })).status).toBe(411);
		// Nothing of the refused parts was stored.
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM backup_parts").first<{ n: number }>())!.n).toBe(0);

		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/2`, { token, body: file.slice(PART) })).status).toBe(200);
		const early = await w.call("POST", `/v1/backups/${plan.id}/complete`, { token });
		expect(early.status).toBe(400);
		expect(await early.json()).toMatchObject({ error: "missing_parts", missing: [1] });
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: file.slice(0, PART) })).status).toBe(200);
		expect((await w.call("POST", `/v1/backups/${plan.id}/complete`, { token })).status).toBe(200);
		expect(same(await bytesOf(await w.call("GET", "/v1/backups/latest/content", { token })), file)).toBe(true);
	});

	it("throws away a joined file whose size is not the one that was promised", async () => {
		const token = await w.subscribe("ann@example.com");
		const good = await w.upload(token, pattern(400, 8));
		const plan = (await (await w.call("POST", "/v1/backups", { token, json: { size: 300, kdf: "raw" } })).json()) as any;
		expect((await w.call("PUT", `/v1/backups/${plan.id}/parts/1`, { token, body: pattern(300) })).status).toBe(200);
		// As if the promise had been for one byte more than arrived.
		await env.DB.prepare("UPDATE backups SET size = 301 WHERE id = ?").bind(plan.id).run();
		const done = await w.call("POST", `/v1/backups/${plan.id}/complete`, { token });
		expect(done.status).toBe(400);
		expect(await done.json()).toMatchObject({ error: "wrong_size", expected: 301 });
		// The bad file is gone and the earlier good backup is still the latest.
		expect((await env.BACKUPS.list()).objects.length).toBe(1);
		expect((await w.account(token)).latest.id).toBe(good);
	});

	it("refuses what it cannot make sense of before storing anything", async () => {
		const token = await w.subscribe("ann@example.com");
		for (const body of [{ size: 0, kdf: "raw" }, { size: -5, kdf: "raw" }, { size: 1.5, kdf: "raw" }, { size: "100", kdf: "raw" }, { size: 100 }, { size: 100, kdf: "md5" }, { size: 100, kdf: "raw", sha256: "xyz" }]) {
			expect((await w.call("POST", "/v1/backups", { token, json: body })).status).toBe(400);
		}
		const big = await w.call("POST", "/v1/backups", { token, json: { size: 12_000_001, kdf: "raw" } });
		expect(big.status).toBe(413);
		expect(await big.json()).toMatchObject({ error: "too_large", max_bytes: 12_000_000 });
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM backups").first<{ n: number }>())!.n).toBe(0);
	});

	it("keeps one person's backups out of another's reach", async () => {
		const ann = await w.subscribe("ann@example.com", 1);
		const bob = await w.subscribe("bob@example.com", 2);
		const annFile = pattern(2000, 11);
		const id = await w.upload(ann, annFile);
		// To Bob, Ann's backup does not exist.
		expect((await w.call("GET", `/v1/backups/${id}/content`, { token: bob })).status).toBe(404);
		expect((await w.call("POST", `/v1/backups/${id}/complete`, { token: bob })).status).toBe(404);
		expect((await w.call("GET", "/v1/backups/latest/content", { token: bob })).status).toBe(404);
		expect(((await (await w.call("GET", "/v1/backups", { token: bob })).json()) as any).backups).toEqual([]);
		// Nor can Bob write into an upload Ann has open.
		const open = (await (await w.call("POST", "/v1/backups", { token: ann, json: { size: 300, kdf: "raw" } })).json()) as any;
		expect((await w.call("PUT", `/v1/backups/${open.id}/parts/1`, { token: bob, body: pattern(300) })).status).toBe(404);
		// Each file sits under its own account's name in the storage.
		const keys = (await env.BACKUPS.list()).objects.map((o) => o.key);
		const annId = (await env.DB.prepare("SELECT id FROM accounts WHERE email = 'ann@example.com'").first<{ id: string }>())!.id;
		expect(keys).toEqual([`a/${annId}/${id}`]);
		expect(same(await bytesOf(await w.call("GET", "/v1/backups/latest/content", { token: ann })), annFile)).toBe(true);
	});

	it("stores nothing new once the subscription has ended, but still restores for a while", async () => {
		const token = await w.subscribe("ann@example.com");
		const file = pattern(500, 2);
		await w.upload(token, file);
		const open = (await (await w.call("POST", "/v1/backups", { token, json: { size: 300, kdf: "raw" } })).json()) as any;
		await w.status(1, "canceled");

		const refused = await w.call("POST", "/v1/backups", { token, json: { size: 300, kdf: "raw" } });
		expect(refused.status).toBe(402);
		expect(((await refused.json()) as any).error).toBe("subscription_inactive");
		// An upload that was open when it ended cannot be finished either.
		expect((await w.call("PUT", `/v1/backups/${open.id}/parts/1`, { token, body: pattern(300) })).status).toBe(402);
		expect((await w.call("POST", `/v1/backups/${open.id}/complete`, { token })).status).toBe(402);

		w.now += 29 * DAY;
		expect(same(await bytesOf(await w.call("GET", "/v1/backups/latest/content", { token })), file)).toBe(true);
		w.now += 2 * DAY;
		const late = await w.call("GET", "/v1/backups/latest/content", { token });
		expect(late.status).toBe(402);
		expect(((await late.json()) as any).error).toBe("subscription_ended");
		// Paying again opens it, and the file is still there.
		await w.status(1, "active");
		expect(same(await bytesOf(await w.call("GET", "/v1/backups/latest/content", { token })), file)).toBe(true);
	});

	it("limits the number of backups in a day and of uploads open at once", async () => {
		const token = await w.subscribe("ann@example.com");
		w.settings.MAX_UPLOADS_PER_DAY = "4";
		for (let i = 0; i < 3; i++) expect((await w.call("POST", "/v1/backups", { token, json: { size: 100, kdf: "raw" } })).status).toBe(201);
		// Three are open; a fourth has to wait.
		const waiting = await w.call("POST", "/v1/backups", { token, json: { size: 100, kdf: "raw" } });
		expect(waiting.status).toBe(429);
		// Two hours on, the unfinished ones are given up, but the day's count is spent.
		w.now += 7300;
		expect((await w.call("POST", "/v1/backups", { token, json: { size: 100, kdf: "raw" } })).status).toBe(429);
		w.now += DAY;
		expect((await w.call("POST", "/v1/backups", { token, json: { size: 100, kdf: "raw" } })).status).toBe(201);
		expect((await env.DB.prepare("SELECT COUNT(*) AS n FROM backups WHERE state = 'pending'").first<{ n: number }>())!.n).toBe(1);
	});

	it("says so when there is no backup yet", async () => {
		const token = await w.subscribe("ann@example.com");
		const r = await w.call("GET", "/v1/backups/latest/content", { token });
		expect(r.status).toBe(404);
		expect(((await r.json()) as any).error).toBe("no_backup_yet");
		expect((await w.call("GET", `/v1/backups/${"0".repeat(32)}/content`, { token })).status).toBe(404);
	});
});

describe("which backups are kept", () => {
	const at = (id: string, t: number) => ({ id, completed_at: t });

	it("keeps the newest three and the newest of each of the two weeks before", () => {
		const now = 100 * WEEK + 3 * DAY;
		const list = [
			at("today-3", now - 10), at("today-2", now - 20), at("today-1", now - 30), at("earlier-this-week", now - DAY),
			at("last-week-new", 99 * WEEK + 6 * DAY), at("last-week-old", 99 * WEEK + DAY),
			at("two-weeks-new", 98 * WEEK + 5 * DAY), at("two-weeks-old", 98 * WEEK + 60),
			at("three-weeks", 97 * WEEK + 5 * DAY),
		];
		expect([...keepSet(list, 3, now)].sort()).toEqual(["last-week-new", "today-1", "today-2", "today-3", "two-weeks-new"].sort());
	});

	it("keeps a good backup from last week however many bad ones arrive today", () => {
		const now = 100 * WEEK + 3 * DAY;
		const bad = Array.from({ length: 30 }, (_, i) => at(`bad-${i}`, now - i));
		const kept = keepSet([...bad, at("good", 99 * WEEK + 6 * DAY)], 3, now);
		expect(kept.has("good")).toBe(true);
		expect(kept.size).toBe(4);
	});

	it("keeps everything when there are only a few", () => {
		expect(keepSet([at("b", 50), at("a", 10)], 3, 100).size).toBe(2);
		expect(keepSet([], 3, 100).size).toBe(0);
	});

	it("removes the files of backups that are let go, and only those", async () => {
		const token = await w.subscribe("ann@example.com");
		const start = Math.floor(w.now / WEEK) * WEEK + WEEK;
		// One backup last week, then five this week.
		w.now = start + 2 * DAY;
		const lastWeek = await w.upload(token, pattern(100, 1));
		const ids: string[] = [];
		for (let i = 0; i < 5; i++) {
			w.now = start + WEEK + DAY + i * 3600;
			ids.push(await w.upload(token, pattern(100 + i, 10 + i)));
		}
		const listed = ((await (await w.call("GET", "/v1/backups", { token })).json()) as any).backups.map((b: any) => b.id);
		expect(listed).toEqual([ids[4], ids[3], ids[2], lastWeek]);
		const stored = (await env.BACKUPS.list()).objects.map((o) => o.key.split("/")[2]).sort();
		expect(stored).toEqual([ids[4], ids[3], ids[2], lastWeek].sort());
		// The one from last week still restores, by its id.
		const back = await w.call("GET", `/v1/backups/${lastWeek}/content`, { token });
		expect(same(await bytesOf(back), pattern(100, 1))).toBe(true);
		expect((await w.call("GET", `/v1/backups/${ids[0]}/content`, { token })).status).toBe(404);
	});
});
