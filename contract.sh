#!/bin/bash
# Writes the types of the pages for the browser, from crates/repolice-server/src/pages.rs.
set -euo pipefail
cd "$(dirname "$0")"
WRITE_CONTRACT=1 SQLX_OFFLINE=true cargo test --quiet --package repolice-server the_contract_of_the_browser_is_current
