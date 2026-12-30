// Accounts, the passes devices hold, sign-in codes, and "not too often".

import { codeEmail } from "./email";
import type { StripeSubscription } from "./stripe";
import type { Account, Deps, Env } from "./types";
import { HttpError, hmacHex, intVar, randomCode, randomHex, randomToken, sameText, sha256Hex } from "./util";

const DAY = 86_400;
/** Statuses under which a backup may be uploaded. `past_due` is Stripe still retrying the card. */
const ENTITLED = new Set(["active", "trialing", "past_due", "free"]);
const TOKENS_PER_ACCOUNT = 20;
const CODE_LIFE = 600;
const CODE_ATTEMPTS = 5;
const REVIEW_TRIES_PER_DAY = 40;

export const isEntitled = (status: string): boolean => ENTITLED.has(status);
export const canUpload = (a: Account): boolean => ENTITLED.has(a.status);
/** Restoring keeps working for a while after a subscription ends. */
export const canDownload = (a: Account, now: number): boolean => canUpload(a) || (a.grace_until !== null && now < a.grace_until);

export function normalEmail(v: unknown): string | null {
	if (typeof v !== "string") return null;
	const e = v.trim().toLowerCase();
	if (e.length > 254 || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e)) return null;
	return e;
}

/**
 * Before the service opens to everyone (INVITE_ONLY = "1") only invited addresses, and
 * accounts that exist already, may sign in. An invited address's account is free.
 */
export const inviteOnly = (env: Env): boolean => env.INVITE_ONLY === "1";

/**
 * The beta door (BETA_SIGNUP = "1"; Matt, 2026-12-21: a beta tester downloads the app,
 * asks for a code and uses the backup at once, with nobody adding them by hand). While it
 * is open, any address may ask for a code, and the first sign-in puts the address on the
 * invitation list. So its account is free like a hand-invited one, and it keeps its place
 * when the door is closed again ("0"). It has no effect once the service is open to all.
 */
export const betaSignup = (env: Env): boolean => env.BETA_SIGNUP === "1";

/**
 * The reviewer's sign-in (2026-12-29). An app store's reviewer has to reach every part of
 * the app and cannot read a mailbox, so the store asks for a sign-in that works without
 * one. REVIEW_EMAIL and REVIEW_CODE (eight digits), both set with `wrangler secret put`,
 * name one address whose code is always the same. No email is sent to it. Unset, or with
 * a code that is not eight digits, there is no such address. Its account is an account
 * like any other: free at every stage of the service, and it can read nobody else's backup.
 */
export function isReviewer(env: Env, email: string): boolean {
	const reviewer = normalEmail(env.REVIEW_EMAIL);
	return reviewer !== null && reviewer === email && /^\d{8}$/.test(env.REVIEW_CODE ?? "");
}

export async function isInvited(env: Env, email: string): Promise<boolean> {
	return (await env.DB.prepare("SELECT 1 AS one FROM invites WHERE email = ?").bind(email).first()) !== null;
}

/**
 * Whether this address may ask for a code now. While the service is invitation-only the
 * answer tells an asker whether an address is on the list or has an account. That is
 * accepted for the few weeks it lasts: the list is a handful of testers, and nothing else
 * about them can be learned. Once open, every address is treated alike again.
 */
export async function mayEnter(env: Env, email: string): Promise<boolean> {
	if (!inviteOnly(env) || betaSignup(env) || isReviewer(env, email)) return true;
	return (await isInvited(env, email)) || (await accountByEmail(env, email)) !== null;
}

export function accountById(env: Env, id: string): Promise<Account | null> {
	return env.DB.prepare("SELECT * FROM accounts WHERE id = ?").bind(id).first<Account>();
}

export function accountByEmail(env: Env, email: string): Promise<Account | null> {
	return env.DB.prepare("SELECT * FROM accounts WHERE email = ?").bind(email).first<Account>();
}

function requirePepper(env: Env): string {
	if (!env.PEPPER) throw new HttpError(503, "not_ready", "Sign-in is not set up yet.");
	return env.PEPPER;
}

// --- Not too often ---

/** Counts one more of `key` in the current window; false once past `limit`. */
export async function allow(env: Env, key: string, limit: number, windowSeconds: number, now: number): Promise<boolean> {
	const window = Math.floor(now / windowSeconds);
	const row = await env.DB.prepare(
		"INSERT INTO limits (k, n, expires_at) VALUES (?, 1, ?) ON CONFLICT(k) DO UPDATE SET n = n + 1 RETURNING n",
	)
		.bind(`${key}:${windowSeconds}:${window}`, (window + 1) * windowSeconds)
		.first<{ n: number }>();
	return (row?.n ?? 1) <= limit;
}

/**
 * The part of a caller's address that one household or one phone holds. An IPv4 address
 * is taken whole. Of an IPv6 address only the first 64 bits count: a home line is handed
 * a whole range behind those, so counting each full address let one caller pass every
 * limit by moving within its own range (third security review, 2026-12-21).
 */
export function callerNet(ip: string): string {
	const a = ip.trim().toLowerCase().split("%")[0] as string;
	if (!a.includes(":")) return a;
	const halves = a.split("::");
	if (halves.length > 2) return a;
	const groups = (s: string | undefined): string[] => (s ? s.split(":") : []);
	const head = groups(halves[0]);
	const tail = groups(halves[1]);
	const last = (tail.length ? tail : head).at(-1) ?? "";
	// An address written with an IPv4 ending ("::ffff:203.0.113.7") is that IPv4 caller.
	if (last.includes(".")) return last;
	const all = halves.length === 2 ? [...head, ...Array<string>(Math.max(0, 8 - head.length - tail.length)).fill("0"), ...tail] : head;
	if (all.length !== 8) return a;
	return `${all
		.slice(0, 4)
		.map((g) => g.replace(/^0+(?=.)/, ""))
		.join(":")}::/64`;
}

/** A stand-in for the caller's address in a counter's name: a keyed hash, so the address is not kept. */
export async function callerKey(env: Env, request: Request): Promise<string> {
	const ip = request.headers.get("cf-connecting-ip") ?? "unknown";
	return (await hmacHex(requirePepper(env), `ip:${callerNet(ip)}`)).slice(0, 32);
}

// --- The subscription, as Stripe reports it ---

/**
 * Brings an account in line with a subscription. The account is the one named by
 * `accountId` (the payment page carried it), else the one holding Stripe's customer,
 * else the one the subscription itself names. Nothing is ever created here, and an
 * email address typed on a payment page is never used to find an account: accounts
 * begin only at sign-in, where the address is proved.
 */
export async function applySubscription(env: Env, now: number, sub: StripeSubscription, accountId: string | null): Promise<Account | null> {
	if (!sub.id || !sub.customer) return null;
	let a: Account | null = accountId ? await accountById(env, accountId) : null;
	if (!a) a = await env.DB.prepare("SELECT * FROM accounts WHERE stripe_customer_id = ?").bind(sub.customer).first<Account>();
	if (!a && sub.accountId) a = await accountById(env, sub.accountId);
	if (!a) return null;
	// A free account stays free whatever Stripe says.
	if (a.status === "free") return a;
	// An account with a working subscription follows that one and no other: neither the
	// late ending of an older subscription nor a second purchase can change it.
	if (a.stripe_subscription_id && a.stripe_subscription_id !== sub.id && canUpload(a)) {
		if (isEntitled(sub.status)) console.error("a second paid subscription arrived for an account that already has one; it is not followed");
		return a;
	}
	const entitled = isEntitled(sub.status);
	const plan = sub.priceId && sub.priceId === env.PRICE_YEARLY ? "yearly" : "monthly";
	const grace = entitled ? null : (a.grace_until ?? now + graceSeconds(env));
	// Another account may already hold this customer (a hand-made change at Stripe);
	// the customer is then left where it is.
	const holder = await env.DB.prepare("SELECT id FROM accounts WHERE stripe_customer_id = ?").bind(sub.customer).first<{ id: string }>();
	const customer = holder && holder.id !== a.id ? a.stripe_customer_id : sub.customer;
	await env.DB.prepare(
		`UPDATE accounts SET status = ?, plan = ?, stripe_customer_id = ?, stripe_subscription_id = ?, period_end = ?,
		                     cancel_at_period_end = ?, grace_until = ?, updated_at = ? WHERE id = ?`,
	)
		.bind(sub.status, plan, customer, sub.id, sub.periodEnd, sub.cancelAtPeriodEnd ? 1 : 0, grace, now, a.id)
		.run();
	return accountById(env, a.id);
}

function graceSeconds(env: Env): number {
	return intVar(env.GRACE_DAYS, 30) * DAY;
}

/** The customer was removed at Stripe: the subscription is over. */
export async function endForCustomer(env: Env, now: number, customerId: string): Promise<void> {
	await env.DB.prepare(
		`UPDATE accounts SET status = 'canceled', grace_until = COALESCE(grace_until, ?), updated_at = ?
		 WHERE stripe_customer_id = ? AND status != 'free'`,
	)
		.bind(now + graceSeconds(env), now, customerId)
		.run();
}

// --- Passes ---

/** Makes a pass for a device. Only its hash is stored; the pass itself is returned once. */
export async function issueToken(env: Env, accountId: string, now: number): Promise<string> {
	const token = randomToken();
	await env.DB.batch([
		env.DB.prepare("INSERT INTO tokens (hash, account_id, created_at, via) VALUES (?, ?, ?, 'code')").bind(await sha256Hex(token), accountId, now),
		// The oldest passes fall away, so the table cannot grow without end.
		env.DB.prepare(
			`DELETE FROM tokens WHERE account_id = ?1 AND hash NOT IN
			   (SELECT hash FROM tokens WHERE account_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2)`,
		).bind(accountId, TOKENS_PER_ACCOUNT),
	]);
	return token;
}

export interface SignedIn {
	account: Account;
	tokenHash: string;
}

export async function authenticate(request: Request, env: Env, ctx: ExecutionContext, now: number): Promise<SignedIn> {
	const signedOut = () => new HttpError(401, "signed_out", "This device is not signed in to Zynk Backup.");
	const m = /^Bearer ([A-Za-z0-9_-]{20,200})$/.exec(request.headers.get("authorization") ?? "");
	if (!m) throw signedOut();
	const tokenHash = await sha256Hex(m[1] as string);
	const account = await env.DB.prepare("SELECT a.* FROM tokens t JOIN accounts a ON a.id = t.account_id WHERE t.hash = ?")
		.bind(tokenHash)
		.first<Account>();
	if (!account) throw signedOut();
	ctx.waitUntil(
		env.DB.prepare("UPDATE tokens SET last_used_at = ? WHERE hash = ? AND (last_used_at IS NULL OR last_used_at < ?)")
			.bind(now, tokenHash, now - 3600)
			.run(),
	);
	return { account, tokenHash };
}

export async function revokeToken(env: Env, tokenHash: string): Promise<void> {
	await env.DB.prepare("DELETE FROM tokens WHERE hash = ?").bind(tokenHash).run();
}

export async function revokeAllTokens(env: Env, accountId: string): Promise<void> {
	await env.DB.prepare("DELETE FROM tokens WHERE account_id = ?").bind(accountId).run();
}

// --- Sign-in by a code sent to the address ---

/**
 * Sends a code to the address, whoever it belongs to. A customer and a stranger are
 * treated exactly alike, so nothing here says whether an address has an account.
 */
export async function startSignIn(env: Env, deps: Deps, email: string, now: number): Promise<void> {
	const pepper = requirePepper(env);
	// The reviewer's code is fixed: there is nothing to make, keep or send.
	if (isReviewer(env, email)) return;
	const who = (await hmacHex(pepper, `email:${email}`)).slice(0, 32);
	const often = () => new HttpError(429, "slow_down", "Too many codes were asked for. Wait a while and try again.");
	if (!(await allow(env, `code15:${who}`, 3, 900, now))) throw often();
	if (!(await allow(env, `codeday:${who}`, 10, DAY, now))) throw often();
	// A stop for the whole service, should someone use it to send mail in bulk.
	if (!(await allow(env, "codes-all", intVar(env.MAX_CODES_PER_DAY, 3000), DAY, now))) {
		console.error("the day's limit on sign-in emails was reached");
		throw new HttpError(503, "busy", "Sign-in is busy just now. Try again later.");
	}
	const code = randomCode();
	await env.DB.batch([
		env.DB.prepare("DELETE FROM codes WHERE expires_at < ?").bind(now),
		env.DB.prepare(
			`INSERT INTO codes (email, mac, expires_at, attempts, created_at) VALUES (?, ?, ?, 0, ?)
			 ON CONFLICT(email) DO UPDATE SET mac = excluded.mac, expires_at = excluded.expires_at, attempts = 0, created_at = excluded.created_at`,
		).bind(email, await hmacHex(pepper, `code:${email}:${code}`), now + CODE_LIFE, now),
	]);
	try {
		await deps.sendEmail(env, codeEmail(email, code));
	} catch (e) {
		console.error("the sign-in email was not sent:", String((e as Error)?.message ?? "").slice(0, 60));
		await env.DB.prepare("DELETE FROM codes WHERE email = ?").bind(email).run();
		throw new HttpError(502, "email_not_sent", "The code could not be sent just now. Try again in a minute.");
	}
}

/**
 * Checks a code: right once, within ten minutes and five tries. The address is then
 * proved, and its account is returned, made now if this is the first time.
 */
export async function finishSignIn(env: Env, email: string, code: string, now: number): Promise<Account> {
	const pepper = requirePepper(env);
	const wrong = () => new HttpError(400, "bad_code", "That code is not right, or it has run out. If you asked more than once, only the newest email's code works. Or ask for a new one.");
	const digits = code.replace(/[\s-]/g, "");
	if (!/^\d{8}$/.test(digits)) throw wrong();
	if (isReviewer(env, email)) {
		// A code that never changes is guarded by the day: forty tries, whoever makes them,
		// each counted before it is checked.
		if (!(await allow(env, "review-tries", REVIEW_TRIES_PER_DAY, DAY, now))) throw wrong();
		if (!sameText(digits, env.REVIEW_CODE as string)) throw wrong();
	} else {
		// Guessing is bounded by the codes themselves: five tries each, ten codes a day, so at
		// most fifty guesses a day at one address out of a hundred million possible codes.
		const row = await env.DB.prepare("SELECT mac, expires_at, attempts FROM codes WHERE email = ?")
			.bind(email)
			.first<{ mac: string; expires_at: number; attempts: number }>();
		if (!row || row.expires_at <= now || row.attempts >= CODE_ATTEMPTS) throw wrong();
		// The try is counted before it is checked, so tries made at the same moment cannot outrun the limit.
		const counted = await env.DB.prepare("UPDATE codes SET attempts = attempts + 1 WHERE email = ? AND mac = ? AND attempts < ?")
			.bind(email, row.mac, CODE_ATTEMPTS)
			.run();
		if (counted.meta.changes !== 1) throw wrong();
		if (!sameText(await hmacHex(pepper, `code:${email}:${digits}`), row.mac)) throw wrong();
		const spent = await env.DB.prepare("DELETE FROM codes WHERE email = ? AND mac = ?").bind(email, row.mac).run();
		if (spent.meta.changes !== 1) throw wrong();
	}
	// The first proof of an address makes its account, with a salt of its own.
	await env.DB.prepare(
		`INSERT INTO accounts (id, email, status, plan, kdf_salt, created_at, updated_at) VALUES (?, ?, 'none', NULL, ?, ?, ?)
		 ON CONFLICT(email) DO NOTHING`,
	)
		.bind(randomHex(16), email, randomHex(32), now, now)
		.run();
	// Through the beta door, the first proof of an address is its invitation. Only a typed
	// code counts: an address that was merely asked about is not put on the list.
	if (inviteOnly(env) && betaSignup(env)) {
		await env.DB.prepare("INSERT OR IGNORE INTO invites (email, created_at) VALUES (?, ?)").bind(email, now).run();
	}
	// An invited person, before the service opens, has a free account. One who has paid keeps theirs.
	// The reviewer's account is free at every stage.
	if (isReviewer(env, email) || (inviteOnly(env) && (await isInvited(env, email)))) {
		await env.DB.prepare("UPDATE accounts SET status = 'free', plan = 'free', grace_until = NULL, updated_at = ? WHERE email = ? AND status = 'none'")
			.bind(now, email)
			.run();
	}
	const account = await accountByEmail(env, email);
	if (!account) throw wrong();
	return account;
}
