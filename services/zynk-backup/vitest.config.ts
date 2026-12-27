import path from "node:path";
import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

// The tests run inside the Workers runtime, with a local database and local storage.
// Nothing here reaches Stripe, an email provider or Cloudflare.
export default defineConfig(async () => {
	const migrations = await readD1Migrations(path.join(import.meta.dirname, "migrations"));
	return {
		plugins: [
			cloudflareTest({
				wrangler: { configPath: "./wrangler.jsonc" },
				miniflare: {
					bindings: {
						TEST_MIGRATIONS: migrations,
						STRIPE_SECRET_KEY: "sk_test_stand_in",
						STRIPE_WEBHOOK_SECRET: "whsec_stand_in",
						PEPPER: "a-pepper-for-tests-only",
						EMAIL_API_KEY: "stand-in",
						// The tests run the open service; the invitation tests switch this themselves.
						INVITE_ONLY: "0",
						// The beta door is shut in the tests unless one opens it.
						BETA_SIGNUP: "0",
						PRICE_MONTHLY: "price_month",
						PRICE_YEARLY: "price_year",
						// The smallest part the storage allows, so a two-part backup stays small.
						PART_BYTES: "5242880",
						MAX_BACKUP_BYTES: "12000000",
					},
				},
			}),
		],
		// One test that fills and empties storage ran past the default five seconds on a busy machine.
		test: { setupFiles: ["./test/apply-migrations.ts"], testTimeout: 20_000 },
	};
});
