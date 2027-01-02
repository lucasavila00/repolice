-- Of a group of small packages, which one task looks at: the paths of its packages, as a list of JSON. `package` is then `group:<name>`.
ALTER TABLE checks ADD COLUMN folders JSONB NOT NULL DEFAULT '[]';
