-- People let in before the service opens to everyone (INVITE_ONLY = "1"). An invited
-- address may sign in, and its account is free. Once the service is open this table is
-- not read.
CREATE TABLE invites (
  email TEXT PRIMARY KEY,
  created_at INTEGER NOT NULL
);
