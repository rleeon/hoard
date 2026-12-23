-- Where each machine keeps each save, so another one can show it.
--
-- One row per machine and save. The path comes with the home already written as
-- `~`. Unlinking the machine or deleting the save takes its rows away, and
-- `devices` and `saves` both hang from the account.
--
-- The foreign keys lock `devices` and `saves` for an instant, and one waiting
-- behind a long transaction queues every upload: 5 s and the deploy fails
-- instead, as in 0080.
SET LOCAL lock_timeout = '5s';

CREATE TABLE IF NOT EXISTS device_saves (
    device_id    UUID NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    save_id      TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE,
    path         TEXT NOT NULL,
    version_num  BIGINT,
    PRIMARY KEY (device_id, save_id)
);

CREATE INDEX IF NOT EXISTS idx_device_saves_save ON device_saves(save_id);

-- Only the server reads it.
ALTER TABLE device_saves ENABLE ROW LEVEL SECURITY;
