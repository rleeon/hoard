-- What the user says about a version: its place among the ones kept at the top
-- of the history (NULL for the rest) and a name of their own. `is_pinned`, here
-- since 0005 and never written until now, is what keeps every automatic
-- cleanup away from it.
--
-- Both columns are nullable with no default, so no row is rewritten. The lock
-- is still exclusive for an instant, and one waiting behind a long transaction
-- queues every upload: 5 s and the deploy fails instead, as in 0080.
SET LOCAL lock_timeout = '5s';

ALTER TABLE save_versions
    ADD COLUMN IF NOT EXISTS pin_order INTEGER,
    ADD COLUMN IF NOT EXISTS name      TEXT;
