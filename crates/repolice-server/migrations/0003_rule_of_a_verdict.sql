-- The text of the rule at the last verdict: a wrong report has a review again only when this text changed.
ALTER TABLE reports ADD COLUMN rule_hash TEXT;

-- The old reports take it from their newest review. With no such job it is not known, and the report can have a review one more time.
-- The table `jobs` is of the crate `job-queue`. A new database of a test does not have it yet.
DO $$ BEGIN
  IF to_regclass('jobs') IS NOT NULL THEN
    UPDATE reports SET rule_hash = (
      SELECT jobs.data->>'rule_hash' FROM jobs
        WHERE jobs.queue = reports.repository AND jobs.name IN ('review', 'decide') AND jobs.result IS NOT NULL
          AND jobs.data->'reports' @> to_jsonb(reports.id)
        ORDER BY jobs.id DESC LIMIT 1)
      WHERE state <> 'initial';
  END IF;
END $$;
