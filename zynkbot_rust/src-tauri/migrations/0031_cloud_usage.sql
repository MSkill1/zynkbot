-- What the cloud models were sent and gave back, counted (2026-12-09, usage_log.rs): one
-- row per day, provider and model, on this device. Counts only, nothing of what was asked
-- or answered. Not synced between devices: each counts the calls it made itself.
CREATE TABLE IF NOT EXISTS cloud_usage (
    day TEXT NOT NULL,                              -- the device's own calendar day, YYYY-MM-DD
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    calls INTEGER NOT NULL DEFAULT 0,
    input_tokens INTEGER NOT NULL DEFAULT 0,        -- billed at the full input price
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    searches INTEGER NOT NULL DEFAULT 0,            -- web searches the provider ran itself
    reported_usd REAL NOT NULL DEFAULT 0,           -- the provider's own figure, where it sends one
    reported_calls INTEGER NOT NULL DEFAULT 0,      -- how many of the calls carried such a figure
    PRIMARY KEY (day, provider, model)
);
