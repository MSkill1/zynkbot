-- Zynk Backup: what the service keeps.
--
-- It never holds a backup key, a passphrase, or anything readable from a backup. It
-- holds an email address, the state of the subscription, and where each locked file sits.
--
-- An account begins when someone proves an email address is theirs, by typing the code
-- sent to it. Paying never signs anyone in: a payment is attached to the account whose
-- signed-in device started it.

CREATE TABLE accounts (
  id TEXT PRIMARY KEY,                       -- random, 32 hex characters
  email TEXT NOT NULL UNIQUE,                -- lower case
  status TEXT NOT NULL DEFAULT 'none',       -- Stripe's word for the subscription, or 'free', or 'none'
  plan TEXT,                                 -- 'monthly', 'yearly' or 'free'
  stripe_customer_id TEXT UNIQUE,
  stripe_subscription_id TEXT,
  period_end INTEGER,                        -- paid through this moment (unix seconds)
  cancel_at_period_end INTEGER NOT NULL DEFAULT 0,
  grace_until INTEGER,                       -- set when the subscription ends: restoring works until then
  kdf_salt TEXT NOT NULL,                    -- 64 hex characters, this account's own; not a secret
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

-- A device's pass. Only its SHA-256 is kept, so the table alone signs nobody in.
CREATE TABLE tokens (
  hash TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  last_used_at INTEGER,
  via TEXT NOT NULL                          -- how it was earned; always 'code' today
);
CREATE INDEX tokens_account ON tokens(account_id, created_at);

-- One live sign-in code per address, kept only as a keyed hash.
CREATE TABLE codes (
  email TEXT PRIMARY KEY,
  mac TEXT NOT NULL,
  expires_at INTEGER NOT NULL,
  attempts INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);

-- Counters for "not too often". The key holds a keyed hash, never an address.
CREATE TABLE limits (
  k TEXT PRIMARY KEY,
  n INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);

CREATE TABLE backups (
  id TEXT PRIMARY KEY,                       -- random, 32 hex characters
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  object_key TEXT NOT NULL,
  size INTEGER NOT NULL,                     -- of the locked file, in bytes
  sha256 TEXT,                               -- of the locked file, as the app stated it
  kdf TEXT NOT NULL,                         -- how the app made its key: 'raw', 'argon2id-v1', 'argon2id-v2'
  parts INTEGER NOT NULL,
  part_bytes INTEGER NOT NULL,
  upload_id TEXT,                            -- the storage's upload in progress, while pending
  state TEXT NOT NULL,                       -- 'pending' or 'complete'
  created_at INTEGER NOT NULL,
  completed_at INTEGER
);
CREATE INDEX backups_account ON backups(account_id, state, completed_at);

CREATE TABLE backup_parts (
  backup_id TEXT NOT NULL REFERENCES backups(id) ON DELETE CASCADE,
  n INTEGER NOT NULL,
  etag TEXT NOT NULL,
  PRIMARY KEY (backup_id, n)
);

-- Stripe may send an event twice; each is acted on once.
CREATE TABLE stripe_events (
  id TEXT PRIMARY KEY,
  received_at INTEGER NOT NULL
);
