-- A queue that a person stopped: `take` gives none of its jobs.
CREATE TABLE paused_queues (
  queue TEXT PRIMARY KEY,
  paused_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION job_state(job jobs) RETURNS TEXT STABLE LANGUAGE SQL AS $$
  SELECT CASE
    WHEN job.finished_at IS NOT NULL AND job.result IS NOT NULL THEN 'completed'
    WHEN job.finished_at IS NOT NULL THEN 'failed'
    WHEN job.locked_until > now() THEN 'active'
    WHEN EXISTS (SELECT FROM paused_queues AS paused WHERE paused.queue = job.queue)
      OR EXISTS (SELECT FROM paused_groups AS paused WHERE paused.queue = job.queue AND paused."group" = job."group") THEN 'paused'
    ELSE 'waiting'
  END
$$;
