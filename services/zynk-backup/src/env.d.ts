// Secrets, set with `wrangler secret put`, and one test-only switch. The other
// settings come from wrangler.jsonc through `wrangler types`.
declare namespace Cloudflare {
	interface Env {
		STRIPE_SECRET_KEY: string;
		STRIPE_WEBHOOK_SECRET: string;
		/** A long random value: keys the hashes of sign-in codes and of rate-limit counters. */
		PEPPER: string;
		EMAIL_API_KEY: string;
		/** Where problem reports from the app are passed on. Unset: none are received. Set with `wrangler secret put`, so the address is in no file. */
		REPORT_TO?: string;
		/** The reviewer's sign-in: one address whose code is always REVIEW_CODE (eight digits). Unset: there is none. */
		REVIEW_EMAIL?: string;
		REVIEW_CODE?: string;
		/** Only for a local run against a stand-in for Stripe. Never set in production. */
		STRIPE_API_BASE?: string;
		/** Only for a local run against a stand-in for the email provider. Never set in production. */
		EMAIL_API_BASE?: string;
	}
}
