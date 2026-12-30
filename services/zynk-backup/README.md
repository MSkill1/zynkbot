# Zynk Backup: the service

This is the small service behind **Zynk Backup**, the backup that ContainAI hosts for
people who would rather not set up their own storage. It runs on Cloudflare (a Worker,
a D1 database and an R2 bucket) and takes payment through Stripe.

Backing up to your own storage stays free and does not touch this service at all.

## What it holds, and what it never holds

It holds an email address, the state of the subscription, and each backup as the
locked file the app sent.

It never holds a backup key, a passphrase, or anything readable from a backup. The app
locks the backup on the person's own device (AES-256-GCM) before any of it leaves, and
only that person has the key. The service moves bytes and never reads them. Nobody at
ContainAI can open a backup, and nobody can recover a lost passphrase.

A person can have all of it removed: "Delete my account" in the app's Zynk Backup box
(`src/delete_account.ts`). A subscription is ended at Stripe first; if Stripe cannot be
told, nothing is removed and the person tries again. Then the backups, the passes of
every device, the invitation and the account's record go, and the service holds nothing
about the address. What stays is at Stripe: its own record of payments already made.
The same address may sign in again later, as a new account with nothing in it.

Each account gets a random salt of its own (`salt` in the account's details). It is not
a secret. The app mixes it in when it turns a passphrase into a key, so a list of
guessed passphrases has to be tried against one person at a time.

## How a person gets in

1. **Prove the address.** The app sends an email address to `/v1/signin/start`. The
   service emails an eight-digit code, good for ten minutes and five tries; an address
   gets at most three codes in fifteen minutes and ten in a day. The app
   sends the code to `/v1/signin/verify` and gets a pass, a long random secret that the
   device keeps. A customer's address and a stranger's are treated exactly alike.
2. **Pay, if there is no subscription yet.** The signed-in app asks `/v1/checkout` for
   a payment page and opens it in the browser. Stripe runs the page, the renewals, the
   receipts, and the page for changing a card or canceling (`/v1/portal`).
3. **Stripe tells the service** (`/v1/stripe/webhook`, signed). The payment carries the
   account's id, so it lands on the account whose device started it.

Paying never signs anyone in. Only the code sent to the address does, on the first
device and on every later one. An address typed on a payment page is never used to find
an account. This is what stops someone from paying their way into another person's
account.

## Storing and restoring

A backup is sent in parts of 16 MB, so its size is not limited by what one request may
carry: `POST /v1/backups`, then `PUT /v1/backups/<id>/parts/<n>` for each part, then
`POST /v1/backups/<id>/complete`. `GET /v1/backups/latest/content` returns the newest
one.

The newest three backups are kept, and the newest of each of the two weeks before this
one. The weekly ones are there so a run of bad backups cannot push out every good one in
a day.

When a subscription ends, nothing new can be stored, and restoring keeps working for
`GRACE_DAYS` (30). Removing an ended account's files is switched off (`DELETE_ENABLED`)
until the policy is decided.

## Addresses

| Call | Who | What |
|---|---|---|
| `POST /v1/signin/start` | anyone | email a code to an address |
| `POST /v1/signin/verify` | anyone | trade the code for a pass |
| `POST /v1/stripe/webhook` | Stripe | news of payments, signed |
| `POST /v1/report` | anyone | a problem report from the app's Report window, passed on by email and kept nowhere; with `security: true` (the window's "This is a security problem" box) the email is titled as a security report |
| `GET /v1/account` | signed in | the subscription, the salt, the newest backup |
| `POST /v1/checkout` | signed in | a payment page, monthly or yearly |
| `POST /v1/portal` | signed in | Stripe's page for the card and canceling |
| `POST /v1/signout`, `/v1/signout-all` | signed in | give up this pass, or every pass |
| `POST /v1/account/delete` | signed in | "Delete my account": ends the subscription at Stripe, then removes every stored backup, every pass, the invitation and the account; the body must carry `confirm: "delete my account"` |
| `GET /v1/backups` | signed in | the backups that are kept |
| `POST /v1/backups` and the part calls | signed in | store a backup |
| `GET /v1/backups/<id or latest>/content` | signed in | get one back |

Every refusal is JSON with `error` (a short code the app keys on) and `message` (a plain
sentence).

## Working on it

Node 22 or newer.

```
npm install
npm test                      # 67 tests, inside the Workers runtime, nothing leaves the machine
npm run check                 # types
node scripts/local_smoke.mjs  # the whole flow over real HTTP, with stand-ins for Stripe and email
```

To try the app against it, keep the service running on this machine and point the app's own trial at it:

```
node scripts/local_service.mjs   # the service at 127.0.0.1:8791, stand-ins for Stripe and email at 8792; Ctrl-C stops it
cd ../../zynkbot_rust/src-tauri
ZYNK_BACKUP_TRIAL=http://127.0.0.1:8791 ZYNK_BACKUP_TRIAL_AID=http://127.0.0.1:8792 \
  cargo test --lib against_the_service_itself -- --ignored --nocapture
```

The trial signs in with the emailed code, is refused before paying, pays, sends a backup of more than two parts and brings it back, types the passphrase on a new device, sees the subscription end, and signs out. The stand-in answers what a person would do by hand: `GET /last-code` gives the code in the newest email, `POST /paid` and `POST /ended` report a payment and a subscription's end to the service, signed as Stripe signs. A debug build of the app shows its Zynk Backup panel when started with `ZYNK_BACKUP_URL=http://127.0.0.1:8791`; a release build has no such door.

## The app's side

`zynkbot_rust/src-tauri/src/commands/zynk_backup.rs` is the client, and `backup.rs` chooses where a backup goes (`destination`): a device signed in to Zynk Backup backs up and restores here, and one that is not uses the person's own storage as before. The address of the service is the constant `SERVICE` in the client. It is empty, so every build made today shows none of this and behaves as it always did; setting it is the last step of going live.

What the app keeps is the email address and the pass, stored like its other keys and carried to the person's paired devices the same way, so signing in on one device signs in all of them. Neither is put into a backup. The locked backup goes up in the parts the service asks for, with its SHA-256 and a note of how the key was made (`raw`, `argon2id-v1`, `argon2id-v2`); a part the storage drops is sent again, up to three times. A download is checked against the SHA-256 the sending device gave.

A passphrase on a signed-in device is at least four words and is turned into the key with the account's own `salt` (Argon2id, 64 MiB, 3 passes). On a device that cannot open the newest stored backup, the passphrase typed has to open it, made that way or the older way with the one fixed salt, or nothing is changed. On a device whose key does open it, a new passphrase is a change of passphrase.


## Putting it on Cloudflare

Done on 11 December 2026 against Stripe's test side (no real money): the database, the
bucket, the deploy, the test product with its two prices, the webhook and the customer
portal. The service answers, and Stripe's signed messages are accepted. The email
provider's key (`EMAIL_API_KEY`) and `REPORT_TO` were set the same day, and the whole
flow was gone through from the app. On the day the service opens, the live
Stripe key, the live webhook secret and the two live price ids replace the test ones,
and the app's `SERVICE` address is set. The steps, in order:

1. `npx wrangler login`
2. `npx wrangler d1 create zynk-backup`, and put the id it prints into `wrangler.jsonc`.
3. `npx wrangler r2 bucket create zynk-backup-files`
4. `npx wrangler d1 migrations apply zynk-backup --remote`
5. In Stripe: one product, "Zynk Backup", with two prices, one by the month and one by the
   year. Put the two price ids into `wrangler.jsonc`. Switch on the customer portal,
   and leave "customers can update their email address" off there: the address is how
   a person signs in, so it is changed by hand, on request.
6. Secrets, each with `npx wrangler secret put <NAME>`: `STRIPE_SECRET_KEY`,
   `STRIPE_WEBHOOK_SECRET`, `PEPPER` (a long random value, made once and never
   changed), `EMAIL_API_KEY`, and `REPORT_TO`, the address problem reports are passed
   on to (a secret so that it is in no file; while it is unset no reports are received).
7. `npx wrangler deploy`
8. In Stripe, add the webhook `https://<the service>/v1/stripe/webhook` for these
   events: `checkout.session.completed`, `customer.subscription.created`,
   `customer.subscription.updated`, `customer.subscription.deleted`,
   `customer.subscription.paused`, `customer.subscription.resumed`, `invoice.paid`,
   `invoice.payment_failed`, `customer.deleted`.

**Before it opens: by invitation.** While `INVITE_ONLY` is `"1"` in `wrangler.jsonc`, only
an invited address, or one that has an account already, may ask for a sign-in code;
anyone else is told "Zynk Backup is not open yet." An invited person's account is free.
`scripts/invite.sh /path/to/addresses.txt` adds addresses from a file, one per line, and
prints only how many. For those few weeks the answer to a sign-in request tells whether
an address is on the list; once `INVITE_ONLY` is `"0"` every address is treated alike
again and the list is not read. The app's own switch is `OPEN` in
`zynkbot_rust/src-tauri/src/commands/zynk_backup.rs`: false grays the box.

**The beta door.** While `BETA_SIGNUP` is `"1"` (and `INVITE_ONLY` is `"1"`), any address
may ask for a code, and its first sign-in puts it on the invites table: the account is
free, like a hand-invited one. Nobody has to be added by hand. Set it to `"0"` and deploy
to close the door; everyone already on the table keeps their account. How many came in:
`SELECT COUNT(*) FROM invites` and `SELECT COUNT(*) FROM accounts`, by count only.

**The reviewer's sign-in.** An app store's reviewer has to reach every part of the app and
cannot read a mailbox, so the store asks for a sign-in that works without one. Two
secrets, `REVIEW_EMAIL` and `REVIEW_CODE` (eight digits), name one address whose code is
always the same: asking for a code sends no email, and that code signs the address in at
any time. Its account is free at every stage of the service and is an account like any
other, so it sees only its own backups. Forty tries a day are allowed at it, right or
wrong, whoever makes them. With either secret missing, or a code that is not eight
digits, there is no such address. Set both with `npx wrangler secret put`, and give them
to nobody but the store.

A free account, for a tester: after they have signed in once,
`scripts/grant_free.sh their@address` marks the account free.

Removing an account and its backups on the person's request is done by hand for now.

## What is logged

Error lines only, through `console.error`. The code never logs an email address, a
pass, a code, or anything from a file.
