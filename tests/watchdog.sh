#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
export EMS_WATCHDOG_STATE_DIR="$tmp/state" PATH="$tmp/bin:$PATH" WATCHDOG_TEST_DIR="$tmp"
for command in docker curl systemctl logger; do
  cat > "$tmp/bin/$command" <<'SCRIPT'
#!/usr/bin/env bash
name=$(basename "$0")
if [[ "$name" == systemctl || "$name" == docker && "${1:-}" == restart ]]; then
  echo "$name $*" >> "$WATCHDOG_TEST_DIR/actions"
fi
if [[ "$name" == curl && -f "$WATCHDOG_TEST_DIR/app-down" ]]; then exit 1; fi
if [[ "$name" == docker && "${1:-}" == exec && -f "$WATCHDOG_TEST_DIR/db-down" ]]; then exit 1; fi
exit 0
SCRIPT
  chmod +x "$tmp/bin/$command"
done
run_check() { bash "$root/scripts/watchdog.sh"; }
touch "$tmp/app-down"
run_check
[[ ! -f "$tmp/actions" ]]
rm "$tmp/app-down"
run_check
touch "$tmp/app-down"
run_check
[[ ! -f "$tmp/actions" ]]
run_check
grep -q 'systemctl --user restart ems2-rust.service' "$tmp/actions"
grep -q 'systemctl --user start ems2-rust-diagnose' "$tmp/actions"
rm "$tmp/app-down" "$tmp/actions"
touch "$tmp/db-down"
run_check
[[ ! -f "$tmp/actions" ]]
run_check
grep -q 'docker restart ems2-rust-postgres' "$tmp/actions"
echo 'Watchdog checks passed'
