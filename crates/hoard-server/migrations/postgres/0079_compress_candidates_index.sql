-- The compression sweep's raw branch, indexed down to the blobs it can pick.
--
-- idx_cloud_blobs_raw_created held every blob with `encoding IS NULL`, but the
-- sweep never takes one under 1 MiB (`compress.rs::MIN_BLOB_BYTES`), so those
-- stay NULL for good and the index only ever grew. On 2026-12-07 it held
-- 143,175 rows of which 3 were big enough: each sweep went through all of them,
-- table included, to find none. 34.6 s and 40k buffers a sweep, 1,118 sweeps in
-- four days, 327 minutes of a database sharing one CPU with the server.
--
-- The literal has to stay equal to the one `eligible()` writes into its SQL: a
-- partial index is only used when the query's own predicate implies it.
--
-- Built inline like 0078, for the reason given there. New blobs wait while it
-- builds; if the lock can't be had in 5 s the migration fails and the deploy
-- with it.
SET LOCAL lock_timeout = '5s';
CREATE INDEX IF NOT EXISTS idx_cloud_blobs_raw_big_created
    ON cloud_blobs (created_at)
    WHERE encoding IS NULL AND size_bytes >= 1048576;
DROP INDEX IF EXISTS idx_cloud_blobs_raw_created;
