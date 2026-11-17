-- sync_log, summed up once a row is old enough to stop mattering one by one.
--
-- sync_log had never been pruned: 267,160 rows and 133 MB on 2026-11-16, five
-- months after its first one, 87 MB of it indexes. Past a window the server
-- (`cloud::sync_log_rollup`) folds the rows into this table, one per account,
-- day and kind with how many there were and their bytes, and deletes them in
-- the same statement. "This account had 20 quota blocks that day" survives;
-- which save, which version, which minute does not.
--
-- `day` is a Madrid date because that is how the admin panel draws its days,
-- and a UTC date could not be moved onto them afterwards.

CREATE TABLE IF NOT EXISTS sync_log_daily (
    user_id UUID   NOT NULL REFERENCES profiles(user_id) ON DELETE CASCADE,
    day     DATE   NOT NULL,
    kind    TEXT   NOT NULL,
    events  BIGINT NOT NULL,
    bytes   BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, day, kind)
);

ALTER TABLE sync_log_daily ENABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS sync_log_daily_self ON sync_log_daily;
CREATE POLICY sync_log_daily_self ON sync_log_daily
    FOR SELECT USING ((SELECT auth.uid()) = user_id);

-- The roll-up walks the table oldest first. Without this every batch read all
-- of it. Building it holds back sync_log inserts for about a second.
SET LOCAL lock_timeout = '5s';
CREATE INDEX IF NOT EXISTS idx_sync_log_at ON sync_log (at);

-- ---- the admin panel's all-time numbers
--
-- `admin_metrics()` and `admin_metrics_trends()` carry the admin's uid, so the
-- first lives in private migrations (0039, last rewritten by 0074) and the
-- second was applied by hand: neither can be edited here (see 0055). This runs
-- after 0074 on purpose, so it patches the body that is live.
-- Their windows are 60 days at most, inside what the roll-up leaves alone; what
-- reads all of history is patched here to add the summed days: who never
-- synced, who went dormant, the totals, the first day, and the trends' daily
-- uploads, downloads and active accounts. Text swapped on the live definition,
-- each piece required to appear exactly once, or the migration fails the
-- deploy instead of leaving a function half rewritten.

CREATE FUNCTION pg_temp.replace_once(body text, old text, new text)
RETURNS text
LANGUAGE plpgsql
AS $f$
DECLARE
  n int := (length(body) - length(replace(body, old, ''))) / length(old);
BEGIN
  IF n <> 1 THEN
    RAISE EXCEPTION 'expected one % in the function body, found %',
      quote_literal(left(old, 80)), n;
  END IF;
  RETURN replace(body, old, new);
END
$f$;

DO $$
DECLARE
  def text;
BEGIN
  IF to_regprocedure('public.admin_metrics()') IS NULL THEN
    RETURN;
  END IF;
  def := pg_get_functiondef('public.admin_metrics()'::regprocedure);
  IF def LIKE '%sync_log_daily%' THEN
    RETURN;
  END IF;

  def := pg_temp.replace_once(def,
$a$and not exists (select 1 from sync_log l where l.user_id = p.user_id)),$a$,
$b$and not exists (select 1 from sync_log l where l.user_id = p.user_id)
                       and not exists (select 1 from sync_log_daily d where d.user_id = p.user_id)),$b$);

  def := pg_temp.replace_once(def,
$a$and exists (select 1 from sync_log l where l.user_id = p.user_id)$a$,
$b$and (exists (select 1 from sync_log l where l.user_id = p.user_id)
                           or exists (select 1 from sync_log_daily d where d.user_id = p.user_id))$b$);

  def := pg_temp.replace_once(def,
$a$'total_all', (select count(*) from sync_log),$a$,
$b$'total_all', (select count(*) from sync_log)
                   + (select coalesce(sum(events), 0) from sync_log_daily)::bigint,$b$);

  def := pg_temp.replace_once(def,
$a$'first_at',  (select min(at) from sync_log),$a$,
$b$'first_at',  least((select min(at) from sync_log),
                        (select min(day)::timestamp at time zone tz from sync_log_daily)),$b$);

  def := pg_temp.replace_once(def,
$a$select kind, count(*) c from sync_log group by kind) z),$a$,
$b$select kind, sum(c)::bigint c from (
          select kind, count(*) c from sync_log group by kind
          union all
          select kind, sum(events) from sync_log_daily group by kind) k
         group by kind) z),$b$);

  def := pg_temp.replace_once(def,
$a$'bytes_dn_all', (select coalesce(sum(bytes), 0) from sync_log where kind = 'download'),$a$,
$b$'bytes_dn_all', (select coalesce(sum(bytes), 0) from sync_log where kind = 'download')
                      + (select coalesce(sum(bytes), 0) from sync_log_daily where kind = 'download'),$b$);

  def := pg_temp.replace_once(def,
$a$'bytes_up_all', (select coalesce(sum(bytes), 0) from sync_log where kind = 'upload'),$a$,
$b$'bytes_up_all', (select coalesce(sum(bytes), 0) from sync_log where kind = 'upload')
                      + (select coalesce(sum(bytes), 0) from sync_log_daily where kind = 'upload'),$b$);

  EXECUTE def;
END
$$;

DO $$
DECLARE
  def text;
BEGIN
  IF to_regprocedure('public.admin_metrics_trends()') IS NULL THEN
    RETURN;
  END IF;
  def := pg_get_functiondef('public.admin_metrics_trends()'::regprocedure);
  IF def LIKE '%sync_log_daily%' THEN
    RETURN;
  END IF;

  def := pg_temp.replace_once(def,
$a$(select min(at) from sync_log)) at time zone tz)::date$a$,
$b$(select min(at) from sync_log),
                (select min(day)::timestamp at time zone tz from sync_log_daily)) at time zone tz)::date$b$);

  -- One row per account and day first, so an account counts once a day
  -- whichever table its day is in.
  def := pg_temp.replace_once(def,
$a$  sl as (
    select (at at time zone tz)::date d,
           count(*) filter (where kind = 'upload')                    up,
           count(*) filter (where kind = 'download')                  dn,
           coalesce(sum(bytes) filter (where kind = 'upload'), 0)     up_b,
           coalesce(sum(bytes) filter (where kind = 'download'), 0)   dn_b,
           count(distinct user_id)                                    act
      from sync_log
     where kind in ('upload', 'download')
     group by 1
  ),$a$,
$b$  sl as (
    select d,
           sum(up)::bigint                                            up,
           sum(dn)::bigint                                            dn,
           sum(up_b)::bigint                                          up_b,
           sum(dn_b)::bigint                                          dn_b,
           count(distinct user_id)                                    act
      from (select (at at time zone tz)::date d, user_id,
                   count(*) filter (where kind = 'upload')                up,
                   count(*) filter (where kind = 'download')              dn,
                   coalesce(sum(bytes) filter (where kind = 'upload'), 0) up_b,
                   coalesce(sum(bytes) filter (where kind = 'download'), 0) dn_b
              from sync_log
             where kind in ('upload', 'download')
             group by 1, 2
            union all
            select day, user_id,
                   coalesce(sum(events) filter (where kind = 'upload'), 0),
                   coalesce(sum(events) filter (where kind = 'download'), 0),
                   coalesce(sum(bytes) filter (where kind = 'upload'), 0),
                   coalesce(sum(bytes) filter (where kind = 'download'), 0)
              from sync_log_daily
             where kind in ('upload', 'download')
             group by 1, 2) x
     group by d
  ),$b$);

  EXECUTE def;
END
$$;

DROP FUNCTION pg_temp.replace_once(text, text, text);
