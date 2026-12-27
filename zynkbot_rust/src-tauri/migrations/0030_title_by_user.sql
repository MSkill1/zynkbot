-- A thread's title, when the person typed it, is theirs: the app's own naming
-- (thread_names.rs, 2026-12-07) never writes over it.
ALTER TABLE conversation_sessions ADD COLUMN title_by_user INTEGER NOT NULL DEFAULT 0;
