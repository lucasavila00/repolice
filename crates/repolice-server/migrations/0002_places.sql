-- The places that can break a rule. The tasks are jobs of the crate `job-queue`, which has its own tables.
CREATE TABLE places (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  repository TEXT NOT NULL,
  rule TEXT NOT NULL,
  package TEXT NOT NULL,
  -- The hash of the package when the place was found.
  package_hash TEXT NOT NULL,
  -- From the folder of the package.
  file TEXT NOT NULL,
  code TEXT NOT NULL,
  -- The sentence of the rule.
  sentence TEXT NOT NULL,
  fact TEXT NOT NULL,
  found_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX places_of ON places (repository, rule, package);

-- How a place ended. A place with no row is open.
CREATE TABLE outcomes (
  place BIGINT PRIMARY KEY REFERENCES places (id),
  kind TEXT NOT NULL CHECK (kind IN ('pull_request', 'issue', 'wrong')),
  -- The link, or why the place is wrong.
  value TEXT NOT NULL,
  ended_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
