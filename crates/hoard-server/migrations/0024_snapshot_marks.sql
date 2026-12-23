-- What the user says about a version: its place among the ones kept at the top
-- of the history (NULL for the rest) and a name of their own. `is_pinned`, here
-- since 0004 and never written until now, is what keeps every automatic
-- cleanup away from it.
ALTER TABLE snapshots ADD COLUMN pin_order INTEGER;
ALTER TABLE snapshots ADD COLUMN name TEXT;
