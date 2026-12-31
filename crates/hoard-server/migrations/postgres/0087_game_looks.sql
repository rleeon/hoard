-- The name, the cover and the background picked for each game, on every machine of
-- the account. A picture is its link in the store that has it, never the picture.
--
-- One row per thing picked. A null value is one given up: the row stays, or a
-- machine that was off would not hear of it.
CREATE TABLE IF NOT EXISTS game_looks (
    user_id     UUID NOT NULL REFERENCES profiles(user_id) ON DELETE CASCADE,
    game_slug   TEXT NOT NULL,
    field       TEXT NOT NULL,
    value       TEXT,
    changed_at  BIGINT NOT NULL,
    PRIMARY KEY (user_id, game_slug, field)
);

-- Every machine asks for what is new every few minutes.
CREATE INDEX IF NOT EXISTS idx_game_looks_changed ON game_looks(user_id, changed_at);

-- Only the server reads it.
ALTER TABLE game_looks ENABLE ROW LEVEL SECURITY;
