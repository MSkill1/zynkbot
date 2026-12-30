// Storing and returning backups. Every file arrives already locked on the person's
// device; this code moves bytes and never reads them.

import { allow, canDownload, canUpload } from "./accounts";
import type { Account, Backup, Env } from "./types";
import { HttpError, intVar, randomHex } from "./util";

const WEEK = 604_800;
const KDFS = new Set(["raw", "argon2id-v1", "argon2id-v2"]);
const PENDING_AT_ONCE = 3;

export interface BackupView {
	id: string;
	size: number;
	sha256: string | null;
	kdf: string;
	created_at: number;
}

const view = (b: Backup): BackupView => ({ id: b.id, size: b.size, sha256: b.sha256, kdf: b.kdf, created_at: b.completed_at ?? b.created_at });

export const maxBytes = (env: Env): number => intVar(env.MAX_BACKUP_BYTES, 2_147_483_648);
/** Parts of one size, the last one smaller: what the storage asks of an upload in parts. */
export const partBytes = (env: Env): number => Math.max(5_242_880, intVar(env.PART_BYTES, 16_777_216));

function inactive(): HttpError {
	return new HttpError(402, "subscription_inactive", "Zynk Backup is not active for this account, so nothing new can be stored.");
}

async function completeBackups(env: Env, accountId: string): Promise<Backup[]> {
	const r = await env.DB.prepare(
		"SELECT * FROM backups WHERE account_id = ? AND state = 'complete' ORDER BY completed_at DESC, rowid DESC",
	)
		.bind(accountId)
		.all<Backup>();
	return r.results;
}

export async function listBackups(env: Env, account: Account): Promise<BackupView[]> {
	return (await completeBackups(env, account.id)).map(view);
}

export async function latestBackup(env: Env, account: Account): Promise<BackupView | null> {
	const b = await env.DB.prepare(
		"SELECT * FROM backups WHERE account_id = ? AND state = 'complete' ORDER BY completed_at DESC, rowid DESC LIMIT 1",
	)
		.bind(account.id)
		.first<Backup>();
	return b ? view(b) : null;
}

async function ownBackup(env: Env, account: Account, id: string): Promise<Backup> {
	const b = await env.DB.prepare("SELECT * FROM backups WHERE id = ? AND account_id = ?").bind(id, account.id).first<Backup>();
	// Another account's backup looks exactly like one that does not exist.
	if (!b) throw new HttpError(404, "no_such_backup", "That backup was not found.");
	return b;
}

/** Opens an upload: the app says how large the locked file is and gets the plan for sending it. */
export async function beginUpload(env: Env, account: Account, body: Record<string, unknown>, now: number): Promise<{ id: string; part_bytes: number; parts: number }> {
	if (!canUpload(account)) throw inactive();
	const size = body.size;
	if (typeof size !== "number" || !Number.isInteger(size) || size <= 0) throw new HttpError(400, "bad_request", "The request was not understood.");
	if (size > maxBytes(env)) throw new HttpError(413, "too_large", "This backup is larger than Zynk Backup stores.", { max_bytes: maxBytes(env) });
	const kdf = body.kdf;
	if (typeof kdf !== "string" || !KDFS.has(kdf)) throw new HttpError(400, "bad_request", "The request was not understood.");
	let sha256: string | null = null;
	if (body.sha256 !== undefined) {
		if (typeof body.sha256 !== "string" || !/^[a-f0-9]{64}$/.test(body.sha256)) throw new HttpError(400, "bad_request", "The request was not understood.");
		sha256 = body.sha256;
	}
	if (!(await allow(env, `upload:${account.id}`, intVar(env.MAX_UPLOADS_PER_DAY, 24), 86_400, now))) {
		throw new HttpError(429, "slow_down", "Too many backups today. Try again tomorrow.");
	}
	// Uploads left unfinished for two hours are given up; a few may run side by side.
	await abandonPending(env, account.id, now - 7200);
	const pending = await env.DB.prepare("SELECT COUNT(*) AS n FROM backups WHERE account_id = ? AND state = 'pending'").bind(account.id).first<{ n: number }>();
	if ((pending?.n ?? 0) >= PENDING_AT_ONCE) throw new HttpError(429, "slow_down", "Another backup is still being sent. Try again in a while.");

	const id = randomHex(16);
	const key = `a/${account.id}/${id}`;
	const size_per_part = partBytes(env);
	const parts = Math.ceil(size / size_per_part);
	const upload = await env.BACKUPS.createMultipartUpload(key);
	await env.DB.prepare(
		`INSERT INTO backups (id, account_id, object_key, size, sha256, kdf, parts, part_bytes, upload_id, state, created_at)
		 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?)`,
	)
		.bind(id, account.id, key, size, sha256, kdf, parts, size_per_part, upload.uploadId, now)
		.run();
	return { id, part_bytes: size_per_part, parts };
}

/** Takes one part. Its length must be exactly what the plan said; sending a part again replaces it. */
export async function uploadPart(env: Env, account: Account, id: string, n: number, request: Request): Promise<{ n: number }> {
	if (!canUpload(account)) throw inactive();
	const b = await ownBackup(env, account, id);
	if (b.state !== "pending" || !b.upload_id) throw new HttpError(409, "already_complete", "That backup is already stored.");
	if (!Number.isInteger(n) || n < 1 || n > b.parts) throw new HttpError(400, "bad_part", "That part is not in this backup.");
	const expected = n < b.parts ? b.part_bytes : b.size - b.part_bytes * (b.parts - 1);
	const wrongSize = () => new HttpError(400, "wrong_size", "That part is not the size it was said to be.", { expected });
	// The size is checked from what the sender states, before a byte is read.
	const declared = request.headers.get("content-length");
	if (declared === null) throw new HttpError(411, "length_required", "The size of the part was not stated.", { expected });
	if (declared !== String(expected) || !request.body) throw wrongSize();
	let etag: string;
	try {
		// A second guard: a stream of exactly `expected` bytes, whatever was stated.
		const body = request.body.pipeThrough(new FixedLengthStream(expected));
		const upload = env.BACKUPS.resumeMultipartUpload(b.object_key, b.upload_id);
		etag = (await upload.uploadPart(n, body)).etag;
	} catch (e) {
		const text = String((e as Error)?.message ?? "");
		if (/length|size|bytes/i.test(text)) throw wrongSize();
		console.error("a part was not stored:", text.slice(0, 80));
		throw new HttpError(502, "storage_refused", "The backup could not be stored. Try again in a minute.");
	}
	await env.DB.prepare("INSERT INTO backup_parts (backup_id, n, etag) VALUES (?, ?, ?) ON CONFLICT(backup_id, n) DO UPDATE SET etag = excluded.etag")
		.bind(b.id, n, etag)
		.run();
	return { n };
}

/** Joins the parts into the stored backup, then lets older backups go. Asking twice is harmless. */
export async function completeUpload(env: Env, account: Account, id: string, now: number): Promise<BackupView> {
	const b = await ownBackup(env, account, id);
	if (b.state === "complete") return view(b);
	if (!canUpload(account)) throw inactive();
	if (!b.upload_id) throw new HttpError(409, "already_complete", "That backup is already stored.");
	const rows = (await env.DB.prepare("SELECT n, etag FROM backup_parts WHERE backup_id = ? ORDER BY n").bind(b.id).all<{ n: number; etag: string }>()).results;
	const have = new Set(rows.map((r) => r.n));
	const missing: number[] = [];
	for (let n = 1; n <= b.parts; n++) if (!have.has(n)) missing.push(n);
	if (missing.length > 0) throw new HttpError(400, "missing_parts", "Some parts of the backup have not arrived.", { missing: missing.slice(0, 100) });
	let stored: R2Object;
	try {
		stored = await env.BACKUPS.resumeMultipartUpload(b.object_key, b.upload_id).complete(rows.map((r) => ({ partNumber: r.n, etag: r.etag })));
	} catch (e) {
		console.error("a backup was not joined:", String((e as Error)?.message ?? "").slice(0, 80));
		throw new HttpError(502, "storage_refused", "The backup could not be stored. Try again in a minute.");
	}
	if (stored.size !== b.size) {
		await env.BACKUPS.delete(b.object_key);
		await env.DB.prepare("DELETE FROM backups WHERE id = ?").bind(b.id).run();
		throw new HttpError(400, "wrong_size", "The backup is not the size it was said to be.", { expected: b.size });
	}
	await env.DB.batch([
		env.DB.prepare("UPDATE backups SET state = 'complete', completed_at = ?, upload_id = NULL WHERE id = ? AND state = 'pending'").bind(now, b.id),
		env.DB.prepare("DELETE FROM backup_parts WHERE backup_id = ?").bind(b.id),
	]);
	await prune(env, account.id, now);
	return view({ ...b, state: "complete", completed_at: now });
}

/**
 * Which backups stay: the newest few, and the newest of each of the two weeks before
 * this one. The weekly ones are there so that a run of bad backups, from a fault in the
 * app or from someone holding a stolen pass, cannot push out every good one in a day.
 * `list` is newest first.
 */
export function keepSet(list: { id: string; completed_at: number | null }[], keep: number, now: number): Set<string> {
	const kept = new Set(list.slice(0, Math.max(1, keep)).map((b) => b.id));
	const week = (t: number) => Math.floor(t / WEEK);
	for (const w of [week(now) - 1, week(now) - 2]) {
		const newest = list.find((b) => b.completed_at !== null && week(b.completed_at) === w);
		if (newest) kept.add(newest.id);
	}
	return kept;
}

async function prune(env: Env, accountId: string, now: number): Promise<void> {
	const all = await completeBackups(env, accountId);
	const kept = keepSet(all, intVar(env.KEEP_BACKUPS, 3), now);
	const gone = all.filter((b) => !kept.has(b.id));
	if (gone.length === 0) return;
	// The row goes first: a file left behind costs a little storage, a row left behind
	// would promise a backup that is not there.
	await env.DB.batch(gone.map((b) => env.DB.prepare("DELETE FROM backups WHERE id = ?").bind(b.id)));
	await env.BACKUPS.delete(gone.map((b) => b.object_key));
}

/** Gives up the account's unfinished uploads begun before `before`. */
export async function abandonPending(env: Env, accountId: string | null, before: number): Promise<number> {
	const q = accountId === null
		? env.DB.prepare("SELECT * FROM backups WHERE state = 'pending' AND created_at < ? LIMIT 200").bind(before)
		: env.DB.prepare("SELECT * FROM backups WHERE state = 'pending' AND created_at < ? AND account_id = ? LIMIT 200").bind(before, accountId);
	const stale = (await q.all<Backup>()).results;
	for (const b of stale) {
		if (b.upload_id) {
			try {
				await env.BACKUPS.resumeMultipartUpload(b.object_key, b.upload_id).abort();
			} catch {
				// Already gone at the storage: nothing to give up.
			}
		}
		await env.DB.prepare("DELETE FROM backups WHERE id = ? AND state = 'pending'").bind(b.id).run();
	}
	return stale.length;
}

/** Sends a stored backup back, as the same locked bytes that arrived. `id` may be "latest". */
export async function download(env: Env, account: Account, id: string, now: number): Promise<Response> {
	if (!canDownload(account, now)) {
		throw new HttpError(402, "subscription_ended", "Zynk Backup has ended for this account and the time for restoring has passed.");
	}
	let b: Backup | null;
	if (id === "latest") {
		b = await env.DB.prepare("SELECT * FROM backups WHERE account_id = ? AND state = 'complete' ORDER BY completed_at DESC, rowid DESC LIMIT 1")
			.bind(account.id)
			.first<Backup>();
		if (!b) throw new HttpError(404, "no_backup_yet", "There is no backup stored for this account yet.");
	} else {
		b = await ownBackup(env, account, id);
		if (b.state !== "complete") throw new HttpError(404, "no_such_backup", "That backup was not found.");
	}
	const object = await env.BACKUPS.get(b.object_key);
	if (!object) {
		console.error("a backup's file is missing from storage");
		throw new HttpError(404, "no_such_backup", "That backup was not found.");
	}
	const headers = new Headers({
		"content-type": "application/octet-stream",
		"cache-control": "no-store",
		"x-zynk-backup-id": b.id,
		"x-zynk-size": String(b.size),
		"x-zynk-kdf": b.kdf,
		"x-zynk-created-at": String(b.completed_at ?? b.created_at),
	});
	if (b.sha256) headers.set("x-zynk-sha256", b.sha256);
	return new Response(object.body, { status: 200, headers });
}

/** Removes every backup of an account, files and rows. Used by the cleanup of ended accounts and by "Delete my account". */
export async function deleteAllBackups(env: Env, accountId: string): Promise<number> {
	const all = (await env.DB.prepare("SELECT * FROM backups WHERE account_id = ?").bind(accountId).all<Backup>()).results;
	for (const b of all) {
		if (b.state === "pending" && b.upload_id) {
			try {
				await env.BACKUPS.resumeMultipartUpload(b.object_key, b.upload_id).abort();
			} catch {
				// Already gone.
			}
		}
	}
	const keys = all.filter((b) => b.state === "complete").map((b) => b.object_key);
	if (keys.length > 0) await env.BACKUPS.delete(keys);
	await env.DB.prepare("DELETE FROM backups WHERE account_id = ?").bind(accountId).run();
	return all.length;
}
