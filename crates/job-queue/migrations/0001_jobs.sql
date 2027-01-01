CREATE TABLE jobs (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  queue TEXT NOT NULL,
  -- What kind of job it is.
  name TEXT NOT NULL,
  -- A queue has one job with a key, also after its end.
  key TEXT NOT NULL,
  -- The jobs that `pause` stops together.
  "group" TEXT NOT NULL,
  -- A higher one comes first.
  priority INT NOT NULL,
  data JSONB NOT NULL,
  -- How many times a worker took it.
  attempts INT NOT NULL DEFAULT 0,
  -- A new one at each take: a worker that lost its job cannot end it.
  lock_token TEXT UNIQUE,
  locked_by TEXT,
  locked_until TIMESTAMPTZ,
  added_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  finished_at TIMESTAMPTZ,
  result JSONB,
  -- Why the last attempt failed.
  error TEXT,
  UNIQUE (queue, key),
  CHECK (result IS NULL OR finished_at IS NOT NULL)
);
CREATE INDEX jobs_open ON jobs (queue, priority DESC, id) WHERE finished_at IS NULL;

CREATE TABLE paused_groups (
  queue TEXT NOT NULL,
  "group" TEXT NOT NULL,
  paused_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (queue, "group")
);
