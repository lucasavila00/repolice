-- The checks with the same batch are for one AI. The next push writes the true ones.
ALTER TABLE checks ADD COLUMN batch TEXT;
UPDATE checks SET batch = rule || ' ' || package;
ALTER TABLE checks ALTER COLUMN batch SET NOT NULL;

-- The hash of the package without its tests. `package_hash` has the tests. Empty: the next push gives it.
ALTER TABLE checks ADD COLUMN product_hash TEXT NOT NULL DEFAULT '';

-- No `suspect` look was there since the check came. So its looks are about the full package, also when the package was in repolice before.
ALTER TABLE checks ADD COLUMN is_new BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE checks ALTER COLUMN is_new SET DEFAULT true;
