-- The next review of the rule and the package has this report too, also when it has a verdict. A look found a closed or a wrong one
-- again, or it found no more a right one, or the change that it read touches it. A verdict about the newest code ends this.
ALTER TABLE reports RENAME COLUMN found_again TO needs_review;
