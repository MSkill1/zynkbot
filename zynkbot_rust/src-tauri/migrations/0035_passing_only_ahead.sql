-- 2026-12-26. A fact about a day that had already passed is not a passing fact.
--
-- Since 2026-10-26 the model that lists the facts in a message can mark one as "passing",
-- and a memory marked so leaves recall two weeks later. The models put the mark on far
-- more than errands and parking levels: a flu shot of two months before, a debt paid back
-- in the spring, a death in the family years ago (known issue 261, found by the second
-- half of the memory check). From this version on the app refuses the mark when the
-- fact's day lies before the day it was told (`memory_extras::already_happened`).
--
-- This is the same rule for the memories marked before today (Matt, 2026-12-26: "Go ahead
-- and fix the passing mark."): the mark comes off, and the memory is found in recall
-- again. A stored day that is a 1 January may be the on-device step's stand-in for "some
-- day in the year the fact names", so it counts only when that year was over. A memory
-- with no day, or with a day on or after the day it was told, keeps its mark. Nothing
-- changes for a memory the person kept with "Keep as a long-term memory": it has no mark.
--
-- Sync is suppressed while it happens: every device runs this same migration.
INSERT OR IGNORE INTO sync_suppress (flag) VALUES (1);

UPDATE memories
   SET is_ephemeral = 0, expires_at = NULL
 WHERE is_ephemeral = 1
   AND event_date IS NOT NULL
   AND CASE
         WHEN substr(event_date, 6, 5) = '01-01'
           THEN substr(event_date, 1, 4) < strftime('%Y', created_at, 'localtime')
         ELSE substr(event_date, 1, 10) < COALESCE(date(created_at, 'localtime'), substr(created_at, 1, 10))
       END;

DELETE FROM sync_suppress;
