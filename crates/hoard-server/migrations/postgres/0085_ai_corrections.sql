-- What people correct by hand, next to what the local AI models had said.
--
-- `admin_ai()` graded the models only against the admin's own answers. The people
-- using Hoard answer the same question whenever they pick a folder detection did not
-- offer, or a program for Play. Both already get here, in rows of their own: a
-- correction made in the window cannot carry Ariadne's word, because the walk happens
-- in another process (`hoardd`), so the two are matched here by path.
--
-- Only a pick counts for the score. Leaving a folder does not say it held no saves:
-- people move a library to another disk, or are done with a game. It goes on the card
-- as a hint. So this score says how many real saves a model recognises, and never how
-- much junk it lets through; that is still what the admin's answers are for.

-- One spelling for one path. Ariadne resolves links, which on Windows puts `\\?\` in
-- front, and masks the Steam id; a correction comes as it was typed. No answer had
-- been written down when the prefix was added here, so no subject changed under one.
CREATE OR REPLACE FUNCTION public.ai_path(path text)
RETURNS text
LANGUAGE sql
IMMUTABLE PARALLEL SAFE
AS $$
  SELECT rtrim(regexp_replace(
                 regexp_replace(
                   regexp_replace(lower(replace(path, '\', '/')), '^//\?/(unc/)?', '//'),
                   '^/*[a-z]:', ''),
                 '<steamid>|[0-9]{6,}', '#', 'g'), '/')
$$;

CREATE OR REPLACE FUNCTION public.ai_subject(ai text, path text)
RETURNS text
LANGUAGE sql
IMMUTABLE PARALLEL SAFE
AS $$
  SELECT md5(ai || '|' || public.ai_path(path))
$$;

-- One row per person, machine and thing corrected in the last 90 days, which is how
-- long the decisions last. `decision` is what the model said on that same machine:
-- NEAR when it kept a folder inside or around the one picked, UNSEEN when it never
-- judged it, NULL when that machine had no model yet (or for what was left).
CREATE OR REPLACE FUNCTION public.ai_corrections()
RETURNS TABLE (
    ai text, subject text, user_id uuid, at timestamptz, picked boolean, decision text
)
LANGUAGE sql
STABLE
SET search_path = public
AS $$
  WITH said AS (
    SELECT DISTINCT ON (l.user_id, l.device_id, h.at_path)
           l.user_id, l.device_id, l.received_at AS at, h.picked, h.at_path AS path
      FROM client_logs l
     CROSS JOIN LATERAL (
       SELECT x.picked, ai_path(x.path) AS at_path
         FROM (VALUES
           (true,  CASE WHEN l.fields ->> 'verdict' IN ('manual_added', 'manual_path', 'repointed')
                        THEN l.fields ->> 'to' END),
           (false, CASE WHEN l.fields ->> 'verdict' IN ('untracked', 'repointed')
                        THEN l.fields ->> 'path' END)) AS x(picked, path)
        WHERE x.path <> '') h
     WHERE l.target = 'hoard::telemetry'
       AND l.received_at > now() - interval '90 days'
       AND l.fields ->> 'verdict' IN ('manual_added', 'manual_path', 'repointed', 'untracked')
     ORDER BY l.user_id, l.device_id, h.at_path, l.received_at DESC, h.picked DESC
  ),
  -- The people as an array on purpose. As a join it compared every decision with
  -- every correction: 27 seconds with 457 machines, and the panel gives up at 30.
  judged AS MATERIALIZED (
    SELECT l.user_id, l.device_id, l.received_at AS at,
           l.fields ->> 'decision' AS decision, ai_path(l.fields ->> 'path') AS path
      FROM client_logs l
     WHERE l.target = 'hoard::ai'
       AND l.user_id = ANY (ARRAY(SELECT DISTINCT s.user_id FROM said s WHERE s.picked))
       AND l.fields ->> 'ai' = 'ariadne'
       AND l.fields ->> 'what' = 'folder'
       AND l.fields ->> 'path' <> ''
       AND l.fields ->> 'decision' IS NOT NULL
  ),
  -- A machine starts to count a day before its first decision arrives.
  machines AS (
    SELECT j.user_id, j.device_id, min(j.at) - interval '1 day' AS since
      FROM judged j
     GROUP BY j.user_id, j.device_id
  ),
  -- What it said of that very folder when the person picked it, or else the first
  -- thing after.
  exact AS (
    SELECT DISTINCT ON (s.user_id, s.device_id, s.path)
           s.user_id, s.device_id, s.path, j.decision
      FROM said s
      JOIN judged j ON j.user_id = s.user_id AND j.path = s.path
                   AND j.device_id IS NOT DISTINCT FROM s.device_id
     WHERE s.picked
     ORDER BY s.user_id, s.device_id, s.path,
              j.at <= s.at DESC, abs(extract(epoch FROM j.at - s.at))
  ),
  near AS (
    SELECT DISTINCT s.user_id, s.device_id, s.path
      FROM said s
      JOIN judged j ON j.user_id = s.user_id
                   AND j.device_id IS NOT DISTINCT FROM s.device_id
                   AND j.decision = 'TRACK'
                   AND (starts_with(j.path, s.path || '/') OR starts_with(s.path, j.path || '/'))
     WHERE s.picked
  )
  SELECT 'ariadne', md5('ariadne|' || s.path), s.user_id, s.at, s.picked,
         CASE WHEN NOT s.picked OR m.since IS NULL OR s.at < m.since THEN NULL
              WHEN x.decision = 'TRACK' THEN 'TRACK'
              WHEN n.path IS NOT NULL THEN 'NEAR'
              ELSE coalesce(x.decision, 'UNSEEN') END
    FROM said s
    LEFT JOIN machines m ON m.user_id = s.user_id
                        AND m.device_id IS NOT DISTINCT FROM s.device_id
    LEFT JOIN exact x ON x.user_id = s.user_id AND x.path = s.path
                     AND x.device_id IS NOT DISTINCT FROM s.device_id
    LEFT JOIN near n ON n.user_id = s.user_id AND n.path = s.path
                    AND n.device_id IS NOT DISTINCT FROM s.device_id
  UNION ALL
  -- The program picked for Play, sent with the model's word on it once seen open.
  (SELECT DISTINCT ON (l.user_id, l.device_id, ai_path(l.fields ->> 'exe'))
          'lynceus', ai_subject('lynceus', l.fields ->> 'exe'), l.user_id, l.received_at,
          true, l.fields ->> 'decision'
     FROM client_logs l
    WHERE l.target = 'hoard::ai'
      AND l.fields ->> 'ai' = 'lynceus'
      AND l.fields ->> 'what' = 'picked'
      AND l.fields ->> 'exe' <> ''
    ORDER BY l.user_id, l.device_id, ai_path(l.fields ->> 'exe'), l.received_at DESC)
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

  WITH corrections AS MATERIALIZED (
    SELECT * FROM ai_corrections()
  ),
  hands AS (
    SELECT c.subject,
           count(DISTINCT c.user_id) FILTER (WHERE c.picked) AS picked,
           count(DISTINCT c.user_id) FILTER (WHERE NOT c.picked) AS dropped
      FROM corrections c
     GROUP BY c.subject
  ),
  subjects AS MATERIALIZED (
    SELECT s.*,
           coalesce(h.picked, 0) AS picked,
           coalesce(h.dropped, 0) AS dropped,
           v.answer,
           -- They disagree, or the model could not tell, or never got there. Or both
           -- turn down what somebody picked by hand: agreeing is no proof of being right.
           s.decision NOT IN ('TRACK', 'REJECT', 'GAME', 'NON_GAME')
             OR (s.decision IN ('TRACK', 'GAME')) <> s.hoard
             OR h.picked > 0 AND s.decision IN ('REJECT', 'NON_GAME') AS clash
      FROM ai_subjects() s
      LEFT JOIN ai_verdicts v USING (subject)
      LEFT JOIN hands h USING (subject)
  ),
  waiting AS (
    SELECT s.*, row_number() OVER (PARTITION BY s.ai, s.clash
                                   ORDER BY s.picked > 0 DESC, s.people DESC,
                                            s.at DESC, s.subject) AS nth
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
               'tracked', w.tracked, 'picked', w.picked, 'dropped', w.dropped,
               'app_version', l.app_version, 'os', l.device_os,
               'row', l.fields)
             ORDER BY w.clash DESC, w.picked > 0 DESC, w.people DESC, w.at DESC)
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
    'people', coalesce((
      SELECT jsonb_object_agg(x.ai, x.o)
        FROM (SELECT c.ai, jsonb_build_object(
                       'picked', count(*),
                       'people', count(DISTINCT c.user_id),
                       'right', count(*) FILTER (WHERE c.decision IN ('TRACK', 'GAME')),
                       'near', count(*) FILTER (WHERE c.decision = 'NEAR'),
                       'wrong', count(*) FILTER (WHERE c.decision IN ('REJECT', 'NON_GAME')),
                       'unseen', count(*) FILTER (WHERE c.decision = 'UNSEEN')) AS o
                FROM corrections c
               WHERE c.picked AND c.decision IS NOT NULL
               GROUP BY c.ai) x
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

REVOKE ALL ON FUNCTION public.ai_corrections() FROM public, anon;
