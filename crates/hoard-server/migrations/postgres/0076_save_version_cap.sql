-- A cap on each save's automatic versions, 10 for the saves made from now on.
--
-- On 2026-11-15 the database filled its volume: 2.6 GB, 79 % of it the
-- manifest, one row per file and version, and three quarters of those rows
-- came from versions less than five minutes after the one before. The account
-- cap (0035, 0042) is opt-in, and 486 of 492 accounts never set it.
--
-- The 10 is written by the server when it creates the row, and only for an app
-- that says it can show the cap and lift it (`cas_init`'s `shows_version_cap`):
-- an older app could do neither. Nothing here touches an existing save, so no
-- save loses a version to this. NULL is no cap, as for the account.
--
-- `max_versions_set_at` is when the user chose, so a 10 nobody chose reads
-- apart from a 10 somebody did, and a cap lifted by hand (NULL, with a date)
-- apart from a save that never had one (NULL, NULL).
--
-- The save's cap and the account's are both limits and the stricter applies.
-- Neither lifting one nor raising it can delete anything.

SET LOCAL lock_timeout = '5s';

ALTER TABLE saves
    ADD COLUMN IF NOT EXISTS max_versions integer
        CHECK (max_versions IS NULL OR max_versions BETWEEN 1 AND 10000),
    ADD COLUMN IF NOT EXISTS max_versions_set_at timestamptz;
