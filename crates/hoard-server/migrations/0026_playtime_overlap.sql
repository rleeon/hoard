-- The row of a day that belongs to no game may go below zero: it takes off what two
-- games open at once left in their own rows twice. SQLite can't change a CHECK, so the
-- table is built again; nothing references it.
CREATE TABLE playtime_new (
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    device_fp   TEXT NOT NULL,
    day         TEXT NOT NULL,
    game_slug   TEXT NOT NULL,
    secs        INTEGER NOT NULL CHECK (secs >= 0 OR game_slug = '__other__'),
    updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (user_id, device_fp, day, game_slug)
);
INSERT INTO playtime_new (user_id, device_fp, day, game_slug, secs, updated_at)
    SELECT user_id, device_fp, day, game_slug, secs, updated_at FROM playtime;
DROP TABLE playtime;
ALTER TABLE playtime_new RENAME TO playtime;
CREATE INDEX IF NOT EXISTS idx_playtime_user_day ON playtime(user_id, day);
