-- The highest number this save ever gave a version, for when the newest one is
-- deleted. The head goes back then, and the next upload used to take the deleted
-- number again. A device that had held v90 read the new v90 as the one it already
-- had: it never pulled it, and its own next upload went on top.
--
-- Zero until a head is deleted; `latest_version_num` is the answer before that.
--
-- A constant default doesn't rewrite the table, but it needs the lock: as in 0080,
-- fail in 5 s rather than queue every request behind it.
SET LOCAL lock_timeout = '5s';

ALTER TABLE saves ADD COLUMN IF NOT EXISTS highest_version_num BIGINT NOT NULL DEFAULT 0;

-- The heads deleted while the upload is still in the log: 14 saves on 31-12-2026.
UPDATE saves s
   SET highest_version_num = l.top
  FROM (SELECT save_id, max(version_num) AS top
          FROM sync_log
         WHERE kind = 'upload' AND save_id IS NOT NULL
         GROUP BY save_id) l
 WHERE l.save_id = s.id AND l.top > s.latest_version_num;
