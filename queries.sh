#!/bin/bash
# Checks each SQL query of the crates with the Postgres of compose.yaml, and writes `.sqlx`. It uses a database of its own.
set -euo pipefail
cd "$(dirname "$0")"

docker compose up --detach --wait postgres 2> /dev/null
sql() { docker compose exec -T postgres psql --quiet --username repolice --set ON_ERROR_STOP=1 "$@"; }
sql --command 'DROP DATABASE IF EXISTS queries' --command 'CREATE DATABASE queries'
cat crates/job-queue/migrations/*.sql crates/repolice-server/migrations/*.sql | sql --dbname queries
rm -rf .sqlx && mkdir .sqlx
touch crates/job-queue/src/lib.rs crates/job-queue/src/view.rs crates/job-queue-board/src/lib.rs crates/repolice-server/src/main.rs
export DATABASE_URL=postgres://repolice:dev@localhost:55432/queries SQLX_OFFLINE_DIR=$PWD/.sqlx
cargo check --package job-queue --package repolice-server --all-targets
