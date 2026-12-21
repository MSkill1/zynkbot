-- Pairing, 2026-12-20 (KI-237). Two small tables, both this device's own: neither travels
-- to other devices.

-- (1) A device that could not be told of a newly paired one is told when it is next heard
-- from. One row: `target_peer_id` is to be told of `new_device_id`. The new device's name,
-- address and certificate are read from zynk_devices when the notice goes out, so a
-- device removed here in the meantime is never introduced.
CREATE TABLE IF NOT EXISTS zynk_pending_introductions (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    target_peer_id TEXT NOT NULL,
    new_device_id  TEXT NOT NULL,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (target_peer_id, new_device_id)
);

-- (2) Devices taken out of sync here, and when. A notice of (1) that arrives after its
-- device was removed is older than the removal, and is refused by this.
CREATE TABLE IF NOT EXISTS zynk_removed_devices (
    device_id  TEXT PRIMARY KEY,
    removed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
