-- For `after` and `completed`, which find jobs by a part of their data.
CREATE INDEX jobs_data ON jobs USING GIN (data jsonb_path_ops);
