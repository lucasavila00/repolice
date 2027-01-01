-- The reports: the places that can break a rule. The tasks are jobs of the crate `job-queue`, which has its own tables.
CREATE TABLE reports (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  repository TEXT NOT NULL,
  rule TEXT NOT NULL,
  package TEXT NOT NULL,
  -- From the folder of the package.
  file TEXT NOT NULL,
  code TEXT NOT NULL,
  -- The sentence of the rule.
  sentence TEXT NOT NULL,
  fact TEXT NOT NULL,
  -- initial: no review looked at it. right: a checked report. wrong: it was never true. closed: it was true, and is not now.
  state TEXT NOT NULL DEFAULT 'initial' CHECK (state IN ('initial', 'right', 'wrong', 'closed')),
  -- What the last review says.
  why TEXT,
  found_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  reviewed_at TIMESTAMPTZ,
  CHECK ((state = 'initial') = (why IS NULL) AND (why IS NULL) = (reviewed_at IS NULL))
);
CREATE INDEX reports_of ON reports (repository, rule, package);
