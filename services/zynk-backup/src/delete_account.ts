// "Delete my account": everything the service holds about one person, removed at their word.

import { deleteAllBackups } from "./backups";
import { cancelSubscription } from "./stripe";
import type { Account, Deps, Env } from "./types";

/**
 * Removes an account at its owner's word (Matt, 2026-12-28: "That's an actual hole in the
 * backup feature, not having a delete my account. We need to build that.").
 *
 * A subscription is ended at Stripe first, so that nobody goes on paying for an account
 * that is gone. If Stripe cannot be told, nothing is removed and the person tries again.
 * Then the stored backups go, files and records; then the passes of every device, a
 * sign-in code on its way, the invitation, and the account's own record. Afterwards the
 * service holds nothing about the address. What stays is at Stripe: its own record of
 * payments already made.
 *
 * The same address may sign in again later. That makes a new account, with nothing in it.
 */
export async function deleteAccount(env: Env, deps: Deps, a: Account): Promise<{ backups_removed: number }> {
	if (a.stripe_subscription_id) await cancelSubscription(env, deps, a.stripe_subscription_id);
	const backups_removed = await deleteAllBackups(env, a.id);
	await env.DB.batch([
		env.DB.prepare("DELETE FROM codes WHERE email = ?").bind(a.email),
		env.DB.prepare("DELETE FROM invites WHERE email = ?").bind(a.email),
		// Its passes go with the account (ON DELETE CASCADE).
		env.DB.prepare("DELETE FROM accounts WHERE id = ?").bind(a.id),
	]);
	return { backups_removed };
}
