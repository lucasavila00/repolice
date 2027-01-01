-- The checks: each rule and package of a repository, as the last push saw them, and which models looked at them. A `suspect` or a
-- `hint` job is one look. It is made only when a model asks for one.
CREATE TABLE checks (
  repository TEXT NOT NULL,
  rule TEXT NOT NULL,
  package TEXT NOT NULL,
  rule_hash TEXT NOT NULL,
  package_hash TEXT NOT NULL,
  commit TEXT NOT NULL,
  -- When a hash changed last.
  changed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  -- The model that finished the `suspect` look at these hashes. With none, the check waits for one.
  suspected_by TEXT,
  -- The models that gave their hints at these hashes.
  hinted_by TEXT[] NOT NULL DEFAULT '{}',
  -- The `suspect` look was only about what changed. So a full one is due when the package is quiet.
  had_difference BOOLEAN NOT NULL DEFAULT false,
  -- The package is quiet: the looks that we want now are about the full package.
  is_full BOOLEAN NOT NULL DEFAULT false,
  PRIMARY KEY (repository, rule, package)
);

-- A look found a report that is wrong or closed, so the next review of its rule and package has it too. A verdict ends this.
ALTER TABLE reports ADD COLUMN found_again BOOLEAN NOT NULL DEFAULT false;

-- Before, each check was a `suspect` job that waited, and one model did them all.
-- The table `jobs` is of the crate `job-queue`. A new database of a test does not have it yet.
DO $$
DECLARE
  only_model CONSTANT TEXT := 'deepseek-v4.1-flash-1214';
BEGIN
  IF to_regclass('jobs') IS NULL THEN
    RETURN;
  END IF;

  -- The newest job of a rule and a package has the hashes of now. A full check that waits is still due, also when a check of the
  -- difference has its end at the same hashes.
  INSERT INTO checks (repository, rule, package, rule_hash, package_hash, commit, changed_at, is_full, suspected_by, had_difference)
    SELECT newest.queue, newest.data->>'rule', newest.data->>'package', newest.data->>'rule_hash', newest.data->>'package_hash',
        newest.data->>'commit', newest.added_at, newest.is_full,
        CASE WHEN look.data IS NOT NULL THEN only_model END,
        COALESCE(look.data ? 'base', false)
      FROM (
        SELECT DISTINCT ON (queue, data->>'rule', data->>'package') queue, data, added_at,
            COALESCE((data->>'full')::BOOLEAN, false) AS is_full
          FROM jobs WHERE name = 'suspect' ORDER BY queue, data->>'rule', data->>'package', id DESC) AS newest
      LEFT JOIN LATERAL (
        SELECT jobs.data FROM jobs
          WHERE jobs.queue = newest.queue AND jobs.name = 'suspect' AND jobs.result IS NOT NULL
            AND jobs.data @> jsonb_build_object('rule', newest.data->'rule', 'package', newest.data->'package',
              'rule_hash', newest.data->'rule_hash', 'package_hash', newest.data->'package_hash')
            AND NOT (newest.is_full AND jobs.data ? 'base')
          ORDER BY jobs.id DESC LIMIT 1) AS look ON true;

  -- The next look of this model starts at the commit of its last one. A job that an AI has now ends as usual.
  UPDATE jobs SET data = data || jsonb_build_object('model', only_model)
    WHERE name = 'suspect' AND (result IS NOT NULL OR (finished_at IS NULL AND locked_until > now()));
  UPDATE jobs SET most_attempts = 1 WHERE name = 'suspect' AND finished_at IS NULL AND locked_until > now();
  DELETE FROM jobs WHERE name = 'suspect' AND finished_at IS NULL AND (locked_until IS NULL OR locked_until <= now());

  UPDATE reports SET found_again = true FROM jobs
    WHERE jobs.queue = reports.repository AND jobs.name IN ('review', 'decide') AND jobs.finished_at IS NULL
      AND jobs.data->'reports' @> to_jsonb(reports.id) AND reports.state IN ('wrong', 'closed');
END $$;
