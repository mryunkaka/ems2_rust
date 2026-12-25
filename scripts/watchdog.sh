#!/usr/bin/env bash
set -u
base=/mnt/project/ems2-rust
state_dir="${EMS_WATCHDOG_STATE_DIR:-$base/storage/framework}"
mkdir -p "$state_dir" || exit 1
diagnosis_file="$state_dir/last-ai-diagnosis"

database_ok=1
application_ok=1
docker exec ems2-rust-postgres pg_isready -U ems2_app -d ems2_rust >/dev/null 2>&1 || database_ok=0
curl --silent --fail --max-time 4 -H 'Host: localhost:8082' http://127.0.0.1:8082/up >/dev/null || application_ok=0

record_check() {
  local name="$1" healthy="$2" file="$state_dir/watchdog-$1-failures" count=0
  if (( healthy )); then
    rm -f "$file"
    echo 0
    return
  fi
  if [[ -f "$file" ]]; then read -r count < "$file" || count=0; fi
  [[ "$count" =~ ^[0-9]+$ ]] || count=0
  count=$((count + 1))
  printf '%s\n' "$count" > "$file"
  echo "$count"
}
database_failures=$(record_check database "$database_ok")
application_failures=$(record_check application "$application_ok")
if (( database_failures < 2 && application_failures < 2 )); then exit 0; fi

if (( database_failures >= 2 )); then
  logger -t ems2-rust-watchdog 'PostgreSQL health check failed twice; restarting container'
  docker restart ems2-rust-postgres >/dev/null 2>&1 || docker compose -f "$base/compose.yaml" -p ems2-rust up -d postgres || true
fi
if (( application_failures >= 2 )); then
  logger -t ems2-rust-watchdog 'Laravel Rust /up failed twice; restarting service'
  systemctl --user restart ems2-rust.service || true
fi

now=$(date +%s)
last=0
if [[ -f "$diagnosis_file" ]]; then
  read -r last < "$diagnosis_file" || last=0
fi
[[ "$last" =~ ^[0-9]+$ ]] || last=0
if (( now - last >= 900 )); then
  systemctl --user start ems2-rust-diagnose@ems2-rust.service || true
  printf '%s\n' "$now" > "$diagnosis_file"
fi
