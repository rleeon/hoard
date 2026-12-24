-- What a person answered about the decisions of the local AI models, and the two
-- functions the admin panel reads and writes them with.
--
-- The decisions themselves are `client_logs` rows with target `hoard::ai`
-- (`hoard_agent::ai::report`), gone after 90 days. An answer outlives them, so it
-- keeps a digest of the masked path and never the path. It is about the folder or
-- the program, not about the model: when a newer build decides otherwise, the
-- score is worked out again against the same answer.
--
-- Nothing here reaches anybody's machine. The table is only ever read back by
-- `admin_ai()`.

CREATE TABLE IF NOT EXISTS ai_verdicts (
    subject     TEXT        PRIMARY KEY,
    ai          TEXT        NOT NULL CHECK (ai IN ('ariadne', 'lynceus')),
    answer      TEXT        NOT NULL CHECK (answer IN ('yes', 'no', 'unsure')),
    -- What each side said when it was answered, for when the rows are gone.
    decision    TEXT        NOT NULL,
    hoard       BOOLEAN     NOT NULL,
    answered_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE ai_verdicts ENABLE ROW LEVEL SECURITY;

-- The same folder on two machines is one subject: the path arrives with the name
-- and the Steam id masked, and what is left to iron out is the slashes, the case,
-- the drive and any other long number.
CREATE OR REPLACE FUNCTION public.ai_subject(ai text, path text)
RETURNS text
LANGUAGE sql
IMMUTABLE PARALLEL SAFE
AS $$
  SELECT md5(ai || '|' || regexp_replace(
                            regexp_replace(lower(replace(path, '\', '/')), '^[a-z]:', ''),
                            '[0-9]{6,}', '#', 'g'))
$$;

-- A number out of a row somebody's machine sent. Anything else is NULL, so one
-- odd row does not take the whole panel tab down with a failed cast.
CREATE OR REPLACE FUNCTION public.ai_number(v jsonb)
RETURNS numeric
LANGUAGE sql
IMMUTABLE PARALLEL SAFE
AS $$
  SELECT CASE WHEN jsonb_typeof(v) = 'number' THEN (v #>> '{}')::numeric END
$$;

-- One row per subject: the newest decision, and how many people it happens to.
CREATE OR REPLACE FUNCTION public.ai_subjects()
RETURNS TABLE (
    subject text, ai text, id uuid, at timestamptz, decision text, p numeric,
    hoard boolean, people bigint, tracked bigint
)
LANGUAGE sql
STABLE
SET search_path = public
AS $$
  WITH facts AS MATERIALIZED (
    SELECT l.id, l.user_id, l.received_at, r.ai, r.decision,
           ai_number(l.fields -> 'p') AS p,
           coalesce(r.tracked = 'true', false) AS tracked,
           ai_subject(r.ai, coalesce(r.path, r.exe)) AS subject,
           CASE r.ai WHEN 'lynceus' THEN coalesce(r.hoard = 'true', false)
                     ELSE r.hoard IS NOT NULL END AS hoard
      FROM client_logs l,
           jsonb_to_record(l.fields) AS r(ai text, what text, decision text, hoard text,
                                          tracked text, path text, exe text)
     WHERE l.target = 'hoard::ai'
       AND jsonb_typeof(l.fields) = 'object'
       AND (r.ai, r.what) IN (('ariadne', 'folder'), ('lynceus', 'process'))
       AND r.decision IS NOT NULL
       AND coalesce(r.path, r.exe) IS NOT NULL
  ),
  newest AS (
    SELECT DISTINCT ON (f.subject) f.*
      FROM facts f
     ORDER BY f.subject, f.received_at DESC, f.id
  ),
  crowd AS (
    SELECT f.subject,
           count(DISTINCT f.user_id) AS people,
           count(DISTINCT f.user_id) FILTER (WHERE f.tracked) AS tracked
      FROM facts f
     GROUP BY f.subject
  )
  SELECT n.subject, n.ai, n.id, n.received_at, n.decision, n.p, n.hoard,
         c.people, c.tracked
    FROM newest n JOIN crowd c USING (subject)
$$;

CREATE OR REPLACE FUNCTION public.admin_ai()
RETURNS jsonb
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
SET statement_timeout = '30s'
AS $$
DECLARE
  admin_uid constant uuid := 'f08eb80b-cbe8-4997-b69a-f2b9a5d6630a';
  out_json  jsonb;
BEGIN
  IF auth.uid() IS DISTINCT FROM admin_uid THEN
    RAISE EXCEPTION 'not authorized' USING errcode = '42501';
  END IF;

  WITH subjects AS MATERIALIZED (
    SELECT s.*,
           v.answer,
           -- They disagree, or the model could not tell, or never got there.
           s.decision NOT IN ('TRACK', 'REJECT', 'GAME', 'NON_GAME')
             OR (s.decision IN ('TRACK', 'GAME')) <> s.hoard AS clash
      FROM ai_subjects() s
      LEFT JOIN ai_verdicts v USING (subject)
  ),
  waiting AS (
    SELECT s.*, row_number() OVER (PARTITION BY s.ai, s.clash
                                   ORDER BY s.people DESC, s.at DESC, s.subject) AS nth
      FROM subjects s
     WHERE s.answer IS NULL
  ),
  graded AS (
    SELECT v.ai, v.answer,
           coalesce(s.decision, v.decision) AS decision,
           coalesce(s.hoard, v.hoard) AS hoard
      FROM ai_verdicts v
      LEFT JOIN subjects s USING (subject)
  ),
  files AS MATERIALIZED (
    SELECT l.user_id,
           coalesce(l.fields ->> 'decision', '?') AS decision,
           ai_number(l.fields -> 'size') AS size,
           ai_number(l.fields -> 'stored') AS stored,
           ai_number(l.fields -> 'ms') AS ms
      FROM client_logs l
     WHERE l.target = 'hoard::ai' AND l.fields ->> 'what' = 'file'
  )
  SELECT jsonb_build_object(
    'generated_at', now(),
    'waiting', coalesce((
      SELECT jsonb_agg(jsonb_build_object(
               'subject', w.subject, 'ai', w.ai, 'at', w.at, 'decision', w.decision,
               'p', w.p, 'hoard', w.hoard, 'clash', w.clash, 'people', w.people,
               'tracked', w.tracked, 'app_version', l.app_version, 'os', l.device_os,
               'row', l.fields)
             ORDER BY w.clash DESC, w.people DESC, w.at DESC)
        FROM waiting w JOIN client_logs l ON l.id = w.id
       WHERE w.nth <= CASE WHEN w.clash THEN 60 ELSE 20 END
    ), '[]'::jsonb),
    'counts', coalesce((
      SELECT jsonb_object_agg(x.ai, x.o)
        FROM (SELECT ai, jsonb_build_object(
                       'subjects', count(*),
                       'clash', count(*) FILTER (WHERE clash AND answer IS NULL),
                       'agree', count(*) FILTER (WHERE NOT clash AND answer IS NULL)) AS o
                FROM subjects GROUP BY ai) x
    ), '{}'::jsonb),
    'score', coalesce((
      SELECT jsonb_object_agg(x.ai, x.o)
        FROM (SELECT ai, jsonb_build_object(
                       'answers', count(*),
                       'ai_right', count(*) FILTER (
                          WHERE decision = CASE answer WHEN 'yes' THEN yes ELSE no END),
                       'ai_unsure', count(*) FILTER (WHERE decision NOT IN (yes, no)),
                       'hoard_right', count(*) FILTER (WHERE hoard = (answer = 'yes'))) AS o
                FROM graded,
                     LATERAL (SELECT CASE ai WHEN 'ariadne' THEN 'TRACK' ELSE 'GAME' END AS yes,
                                     CASE ai WHEN 'ariadne' THEN 'REJECT' ELSE 'NON_GAME' END AS no) w
               WHERE answer <> 'unsure'
               GROUP BY ai) x
    ), '{}'::jsonb),
    'proteus', (
      SELECT jsonb_build_object(
               'files', count(*), 'people', count(DISTINCT user_id),
               'size', coalesce(sum(size), 0), 'stored', coalesce(sum(stored), 0),
               'ms', percentile_cont(0.5) WITHIN GROUP (ORDER BY ms::float8),
               'by', coalesce((
                 SELECT jsonb_agg(row_to_json(b) ORDER BY b.files DESC)
                   FROM (SELECT decision, count(*) AS files, sum(size) AS size,
                                sum(stored) AS stored
                           FROM files GROUP BY decision) b), '[]'::jsonb))
        FROM files)
  ) INTO out_json;

  RETURN out_json;
END;
$$;

-- `p_answer` NULL takes the answer back. What each side said is read here and not
-- taken from the caller. False when there is no such subject.
CREATE OR REPLACE FUNCTION public.admin_ai_answer(p_subject text, p_answer text)
RETURNS boolean
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
SET statement_timeout = '30s'
AS $$
DECLARE
  admin_uid constant uuid := 'f08eb80b-cbe8-4997-b69a-f2b9a5d6630a';
BEGIN
  IF auth.uid() IS DISTINCT FROM admin_uid THEN
    RAISE EXCEPTION 'not authorized' USING errcode = '42501';
  END IF;

  IF p_answer IS NULL THEN
    DELETE FROM ai_verdicts WHERE subject = p_subject;
    RETURN found;
  END IF;

  INSERT INTO ai_verdicts (subject, ai, answer, decision, hoard)
  SELECT s.subject, s.ai, p_answer, s.decision, s.hoard
    FROM ai_subjects() s
   WHERE s.subject = p_subject
  ON CONFLICT (subject) DO UPDATE
     SET answer = excluded.answer, decision = excluded.decision,
         hoard = excluded.hoard, answered_at = now();
  RETURN found;
END;
$$;

REVOKE ALL ON FUNCTION public.ai_subjects() FROM public, anon;
REVOKE ALL ON FUNCTION public.admin_ai() FROM public, anon;
REVOKE ALL ON FUNCTION public.admin_ai_answer(text, text) FROM public, anon;
GRANT EXECUTE ON FUNCTION public.admin_ai() TO authenticated;
GRANT EXECUTE ON FUNCTION public.admin_ai_answer(text, text) TO authenticated;
