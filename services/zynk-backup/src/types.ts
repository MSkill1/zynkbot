export type Env = Cloudflare.Env;

export interface Email {
	to: string;
	subject: string;
	text: string;
	/** Where an answer goes, when it is not the sender. Only a problem report has one. */
	replyTo?: string;
}

/** Everything the service reaches outside itself for, so the tests can stand in for it. */
export interface Deps {
	fetch: (input: string, init?: RequestInit) => Promise<Response>;
	/** Unix seconds. */
	now: () => number;
	sendEmail: (env: Env, msg: Email) => Promise<void>;
}

export interface Account {
	id: string;
	email: string;
	status: string;
	plan: string | null;
	stripe_customer_id: string | null;
	stripe_subscription_id: string | null;
	period_end: number | null;
	cancel_at_period_end: number;
	grace_until: number | null;
	kdf_salt: string;
	created_at: number;
	updated_at: number;
}

export interface Backup {
	id: string;
	account_id: string;
	object_key: string;
	size: number;
	sha256: string | null;
	kdf: string;
	parts: number;
	part_bytes: number;
	upload_id: string | null;
	state: string;
	created_at: number;
	completed_at: number | null;
}
