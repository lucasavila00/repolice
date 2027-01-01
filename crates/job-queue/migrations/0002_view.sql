-- When a worker took the job last: how long it waited, and how long it runs.
ALTER TABLE jobs ADD COLUMN taken_at TIMESTAMPTZ;

CREATE FUNCTION job_state(job jobs) RETURNS TEXT STABLE LANGUAGE SQL AS $$
  SELECT CASE
    WHEN job.finished_at IS NOT NULL AND job.result IS NOT NULL THEN 'completed'
    WHEN job.finished_at IS NOT NULL THEN 'failed'
    WHEN job.locked_until > now() THEN 'active'
    WHEN EXISTS (SELECT FROM paused_groups AS paused WHERE paused.queue = job.queue AND paused."group" = job."group") THEN 'paused'
    ELSE 'waiting'
  END
$$;

-- If a job is one of those that a person looks at. NULL is no filter.
CREATE FUNCTION job_matches(job jobs, of_queue TEXT, of_name TEXT, find TEXT) RETURNS BOOLEAN STABLE LANGUAGE SQL AS $$
  SELECT (of_queue IS NULL OR job.queue = of_queue) AND (of_name IS NULL OR job.name = of_name)
    AND (find IS NULL OR strpos(lower(concat_ws(' ', job.id, job.key, job.data, job.result, job.error, job.locked_by)), lower(find)) > 0)
$$;
