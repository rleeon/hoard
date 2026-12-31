-- The name, the cover and the background picked for each game, on every machine of
-- the user. A picture is its link in the store that has it, never the picture.
--
-- One row per thing picked. A null value is one given up: the row stays, or a
-- machine that was off would not hear of it.
CREATE TABLE IF NOT EXISTS game_looks (
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    game_slug   TEXT NOT NULL,
    field       TEXT NOT NULL,
    value       TEXT,
    changed_at  INTEGER NOT NULL,
    PRIMARY KEY (user_id, game_slug, field)
);

CREATE INDEX IF NOT EXISTS idx_game_looks_changed ON game_looks(user_id, changed_at);
