-- Where each machine keeps each save, so another one can show it.
--
-- One row per machine and save. The path comes with the home already written as
-- `~`. Forgetting the machine or deleting the save takes its rows away.
CREATE TABLE IF NOT EXISTS device_saves (
    device_id    TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    save_id      TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE,
    path         TEXT NOT NULL,
    version_num  INTEGER,
    PRIMARY KEY (device_id, save_id)
);

CREATE INDEX IF NOT EXISTS idx_device_saves_save ON device_saves(save_id);
