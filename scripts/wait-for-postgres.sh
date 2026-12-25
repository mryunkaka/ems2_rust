#!/usr/bin/env bash
set -u
for attempt in $(seq 1 60); do
  docker start ems2-rust-postgres >/dev/null 2>&1 || true
  if docker exec ems2-rust-postgres pg_isready -U ems2_app -d ems2_rust >/dev/null 2>&1; then
    exit 0
  fi
  sleep 2
done
logger -t ems2-rust 'PostgreSQL did not become ready within 120 seconds'
exit 1
