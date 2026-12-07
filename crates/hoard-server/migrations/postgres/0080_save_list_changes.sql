-- What the sync poll's fingerprint reads instead of the whole list.
--
-- `/v1/cloud/sync` gets ~2.7 polls a second, and each one hashed every save of
-- the account joined to its latest version: 896k calls in four days of
-- December, 514 minutes of database time, 3.2 s for the 642-save account, all
-- but a sliver of it reading `save_versions` pages off disk because 32 MB of
-- shared buffers can't hold them. Now every write that can change the list
-- leaves a row here, and the fingerprint hashes the account's few rows.
--
-- Append-only, on purpose. A per-account counter bumped in place takes a row
-- lock that every upload of the account queues on, and two transactions
-- touching the same save in opposite order deadlock on it. An insert waits for
-- nobody.
--
-- The fingerprint hashes the count, the sum of the ids and the newest time,
-- not the newest id alone: an id is handed out at insert, not at commit, so a
-- transaction committing after a later one would leave the newest id where it
-- was and its change unseen. Any row arriving moves the count and the sum. The
-- time keeps a database restored from a backup from handing out, behind a
-- different list, ids that clients already hold as an ETag.
--
-- `sync::prune_changes` keeps the newest row per account.
--
-- The triggers lock `saves` and `save_versions` against writes while they are
-- created, and a lock waiting behind a long transaction queues every request
-- that touches either table. If it can't be had in 5 s the migration fails and
-- the deploy with it, as in 0078.
SET LOCAL lock_timeout = '5s';

CREATE TABLE IF NOT EXISTS save_list_changes (
    id      BIGINT      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id UUID        NOT NULL,
    at      TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

CREATE INDEX IF NOT EXISTS save_list_changes_by_user
    ON save_list_changes (user_id, id);

-- Same lockdown as every other per-user table (see 0062).
ALTER TABLE save_list_changes ENABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS save_list_changes_self ON save_list_changes;
CREATE POLICY save_list_changes_self ON save_list_changes
    FOR ALL
    USING ((SELECT auth.uid()) = user_id)
    WITH CHECK ((SELECT auth.uid()) = user_id);

-- One row per account that has a list, so the first poll after this has
-- something to compare against. Every client's old ETag misses once.
INSERT INTO save_list_changes (user_id)
SELECT DISTINCT user_id FROM saves;

-- `saves`: every write moves its account. An update always shows in the list,
-- because `trg_saves_updated_at` bumps `updated_at` and the list carries it.
-- No exception handler: a change that leaves no row here is a version the
-- other devices never hear about, which is worse than the write failing.
CREATE OR REPLACE FUNCTION note_save_list_change() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        INSERT INTO save_list_changes (user_id) VALUES (OLD.user_id);
    END IF;
    IF TG_OP = 'INSERT' THEN
        INSERT INTO save_list_changes (user_id) VALUES (NEW.user_id);
    ELSIF TG_OP = 'UPDATE' THEN
        IF NEW.user_id <> OLD.user_id THEN
            INSERT INTO save_list_changes (user_id) VALUES (NEW.user_id);
        END IF;
    END IF;
    RETURN NULL;
END
$$;

-- `save_versions`: the list only shows a save's latest version, so only a
-- write to that one counts. A new upload shows up when `saves` moves its
-- `latest_version_num` to it, and pruning old versions moves nothing, both as
-- the hash over the list behaved.
CREATE OR REPLACE FUNCTION note_save_list_change_from_version() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE'
       AND NEW.save_id = OLD.save_id AND NEW.version_num = OLD.version_num THEN
        IF (NEW.size_bytes, NEW.sha256, NEW.parent_version, NEW.file_count)
           IS NOT DISTINCT FROM
           (OLD.size_bytes, OLD.sha256, OLD.parent_version, OLD.file_count) THEN
            RETURN NULL;
        END IF;
        INSERT INTO save_list_changes (user_id)
        SELECT s.user_id FROM saves s
         WHERE s.id = NEW.save_id AND s.latest_version_num = NEW.version_num;
        RETURN NULL;
    END IF;
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        INSERT INTO save_list_changes (user_id)
        SELECT s.user_id FROM saves s
         WHERE s.id = OLD.save_id AND s.latest_version_num = OLD.version_num;
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        INSERT INTO save_list_changes (user_id)
        SELECT s.user_id FROM saves s
         WHERE s.id = NEW.save_id AND s.latest_version_num = NEW.version_num;
    END IF;
    RETURN NULL;
END
$$;

DROP TRIGGER IF EXISTS trg_saves_list_change ON saves;
CREATE TRIGGER trg_saves_list_change
    AFTER INSERT OR UPDATE OR DELETE ON saves
    FOR EACH ROW EXECUTE FUNCTION note_save_list_change();

DROP TRIGGER IF EXISTS trg_save_versions_list_change ON save_versions;
CREATE TRIGGER trg_save_versions_list_change
    AFTER INSERT OR UPDATE OR DELETE ON save_versions
    FOR EACH ROW EXECUTE FUNCTION note_save_list_change_from_version();
