#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${EMS2_SOURCE_ROOT:?EMS2_SOURCE_ROOT harus dikonfigurasi}"
if ! result=$(php scripts/export-ems2-medical-center-cache.php "$EMS2_SOURCE_ROOT" 2>/dev/null \
    | target/release/ems2-rust import:medical-center-cache --complete --apply 2>&1); then
    echo "Sinkronisasi snapshot Medical Center gagal." >&2
    exit 1
fi
printf '%s\n' "$result" | grep -E 'Medical Center cache: missing=[0-9]+ inserted=[0-9]+ skipped=[0-9]+ retired=[0-9]+' || true
