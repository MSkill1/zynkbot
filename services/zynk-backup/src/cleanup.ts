// The daily tidy-up.

import { isEntitled } from "./accounts";
import { abandonPending, deleteAllBackups } from "./backups";
import type { Account, Env } from "./types";
import { intVar } from "./util";

const DAY = 86_400;

/**
 * A pass that no device has used for this long stops working, and that device signs in
 * again with a code. The pass of a device in use never runs out this way. Before
 * 2026-12-21 a pass was good for ever, so one left on a device that was given away or
 * lost stayed good too (third security review).
 */
export const PASS_IDLE_DAYS = 365;

export interface CleanupReport {
	uploads_given_up: number;
	accounts_removed: number;
}

export async function cleanup(env: Env, now: number): Promise<CleanupReport> {
	await env.DB.batch([
		env.DB.prepare("DELETE FROM codes WHERE expires_at < ?").bind(now),
		env.DB.prepare("DELETE FROM limits WHERE expires_at < ?").bind(now),
		// An address that was proved but never paid for anything: forgotten after thirty days.
		// It holds no files, and signing in again makes it anew.
		env.DB.prepare(
			`DELETE FROM accounts WHERE status = 'none' AND stripe_customer_id IS NULL AND created_at < ?
			   AND NOT EXISTS (SELECT 1 FROM backups WHERE backups.account_id = accounts.id)`,
		).bind(now - 30 * DAY),
		env.DB.prepare("DELETE FROM stripe_events WHERE received_at < ?").bind(now - 30 * DAY),
		env.DB.prepare("DELETE FROM tokens WHERE COALESCE(last_used_at, created_at) < ?").bind(now - PASS_IDLE_DAYS * DAY),
	]);
	const uploads_given_up = await abandonPending(env, null, now - DAY);
	const accounts_removed = await removeEndedAccounts(env, now);
	return { uploads_given_up, accounts_removed };
}

/**
 * Removes the files and the record of accounts whose subscription ended long ago.
 * Off unless DELETE_ENABLED is "1". An account is only ever removed when all of these
 * hold: its status is not one that allows uploads, it has a restore-until date, and
 * that date passed more than DELETE_AFTER_GRACE_DAYS ago.
 */
export async function removeEndedAccounts(env: Env, now: number): Promise<number> {
	if (env.DELETE_ENABLED !== "1") return 0;
	const cutoff = now - intVar(env.DELETE_AFTER_GRACE_DAYS, 30) * DAY;
	const ended = (
		await env.DB.prepare("SELECT * FROM accounts WHERE grace_until IS NOT NULL AND grace_until < ? LIMIT 50").bind(cutoff).all<Account>()
	).results;
	let removed = 0;
	for (const a of ended) {
		// Checked again here, on the row itself, so that a change to the query above
		// can never widen what is removed.
		if (isEntitled(a.status) || a.grace_until === null || a.grace_until >= cutoff) continue;
		await deleteAllBackups(env, a.id);
		await env.DB.batch([
			env.DB.prepare("DELETE FROM codes WHERE email = ?").bind(a.email),
			// Its passes go with the account (ON DELETE CASCADE).
			env.DB.prepare("DELETE FROM accounts WHERE id = ? AND grace_until IS NOT NULL AND grace_until < ?").bind(a.id, cutoff),
		]);
		removed++;
	}
	return removed;
}
