-- How many times a worker can take the job. Before, this number was the same for all jobs.
ALTER TABLE jobs ADD COLUMN most_attempts INT NOT NULL DEFAULT 3;
ALTER TABLE jobs ALTER COLUMN most_attempts DROP DEFAULT;
-- Before, a lock that ended closed no job. So the jobs that have no end get three more attempts, and none of them ends now.
UPDATE jobs SET most_attempts = attempts + 3 WHERE finished_at IS NULL;

-- When the job ended. The next `take` closes a job whose last lock ended, and until then this function knows it.
CREATE FUNCTION job_ended_at(job jobs) RETURNS TIMESTAMPTZ STABLE LANGUAGE SQL AS $$
  SELECT CASE
    WHEN job.finished_at IS NULL AND job.attempts >= job.most_attempts AND job.locked_until <= now() THEN job.locked_until
    ELSE job.finished_at
  END
$$;

CREATE OR REPLACE FUNCTION job_state(job jobs) RETURNS TEXT STABLE LANGUAGE SQL AS $$
  SELECT CASE
    WHEN job.result IS NOT NULL THEN 'completed'
    WHEN job_ended_at(job) IS NOT NULL THEN 'failed'
    WHEN job.locked_until > now() THEN 'active'
    WHEN EXISTS (SELECT FROM paused_queues AS paused WHERE paused.queue = job.queue)
      OR EXISTS (SELECT FROM paused_groups AS paused WHERE paused.queue = job.queue AND paused."group" = job."group") THEN 'paused'
    ELSE 'waiting'
  END
$$;
