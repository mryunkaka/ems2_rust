#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
name=ems2-roxy-qa-$$
trap 'docker stop "$name" >/dev/null 2>&1 || true' EXIT
docker run --rm -d --name "$name" -e POSTGRES_USER=qa -e POSTGRES_PASSWORD=qa -e POSTGRES_DB=qa postgres:18-alpine >/dev/null
for i in $(seq 1 60); do docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1 && break; sleep 1; done
EMS2_ROXY_QA_CONTAINER="$name" python3 scripts/test_sync_ems2_roxy_history.py -v
