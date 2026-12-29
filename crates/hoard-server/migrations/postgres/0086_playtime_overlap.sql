-- The row of a day that belongs to no game may go below zero: it takes off what two
-- games open at once left in their own rows twice. A day is the sum of its rows for
-- every reader, and in the 60 days to 29-12-2026 seven accounts had days of more than
-- 24 hours on one device, up to 37.
ALTER TABLE playtime DROP CONSTRAINT IF EXISTS playtime_secs_check;
ALTER TABLE playtime ADD CONSTRAINT playtime_secs_check
    CHECK (secs >= 0 OR game_slug = '__other__');
