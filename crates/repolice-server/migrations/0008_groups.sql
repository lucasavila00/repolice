-- One check can be about a group of rules and a group of packages. `rule` and `package` are then `group:<name>`. These lists of JSON
-- have the rules and the packages of each check, also of one that has no group. A report always has its own rule and package.
ALTER TABLE checks ADD COLUMN rules JSONB, ADD COLUMN packages JSONB;
UPDATE checks SET rules = jsonb_build_array(rule), packages = jsonb_build_array(package);
ALTER TABLE checks ALTER COLUMN rules SET NOT NULL, ALTER COLUMN packages SET NOT NULL;

-- No `suspect` look was there since the check came. So its looks are about the full package, also when the package was in repolice before.
ALTER TABLE checks ADD COLUMN is_new BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE checks ALTER COLUMN is_new SET DEFAULT true;
