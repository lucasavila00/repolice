-- Who gets a wrong result from a checked report. The reports that are right now have none before their next review.
ALTER TABLE reports ADD COLUMN level TEXT CHECK (level IS NULL OR (level IN ('user', 'conflict', 'later') AND state = 'right'));
