-- Database review, 2026-12-10. Four small things in one step.

-- (1) When a thread's title was last set, by the person or by the app, so that two
-- devices can tell which title is the newer one. title_by_user (0030) now travels too.
ALTER TABLE conversation_sessions ADD COLUMN title_at TEXT;

-- (2) The queue for the other devices kept the text of every deleted message, and no
-- code ever read it. The queue row now carries the message's name alone, and the texts
-- already kept are removed.
DROP TRIGGER IF EXISTS trg_conv_messages_outbox_ad;
CREATE TRIGGER trg_conv_messages_outbox_ad
AFTER DELETE ON conversation_messages
WHEN NOT EXISTS (SELECT 1 FROM sync_suppress)
BEGIN
  INSERT INTO sync_outbox (table_name, row_sync_id, op, payload)
  VALUES ('conversation_messages', OLD.sync_id, 'delete', NULL);
END;
UPDATE sync_outbox SET payload = NULL WHERE table_name = 'conversation_messages' AND payload IS NOT NULL;

-- (3) A kit's row (a grocery item, a task, a food log entry) is named by its sync_id and
-- by nothing else: two entries may hold the same words ("1 cup coffee" twice in a
-- morning). Its deletion therefore travels without its text, so no device deletes, or
-- refuses, another entry that reads the same. An ordinary memory's deletion still
-- carries its text until sync_outbox::seal_deleted_text turns it into a hash.
DROP TRIGGER IF EXISTS trg_memories_outbox_ad;
CREATE TRIGGER trg_memories_outbox_ad
AFTER DELETE ON memories
WHEN NOT EXISTS (SELECT 1 FROM sync_suppress)
BEGIN
  INSERT INTO sync_outbox (table_name, row_sync_id, op, payload)
  VALUES ('memories', OLD.sync_id, 'delete',
          CASE WHEN OLD.source_type = 'kit' THEN NULL ELSE OLD.content END);
END;

-- (4) The record that a kit's row was deleted, kept under its sync_id ("sync:" and the
-- id) in the table that holds the text hashes of deleted memories. Written by the
-- deletion itself, whoever makes it and whether or not sync is running, so a copy held
-- by a device that was away cannot bring the row back.
CREATE TRIGGER IF NOT EXISTS trg_memories_kit_tombstone_ad
AFTER DELETE ON memories
WHEN OLD.source_type = 'kit' AND OLD.sync_id IS NOT NULL
BEGIN
  INSERT INTO deleted_memory_hashes (content_hash, deleted_at)
  VALUES ('sync:' || OLD.sync_id, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
  ON CONFLICT (content_hash) DO UPDATE SET deleted_at = excluded.deleted_at;
END;
