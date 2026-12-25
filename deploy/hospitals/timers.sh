#!/usr/bin/env bash
# Derive the internal schedules from the installed EMS services, without sharing API credentials.
set -euo pipefail
units="$HOME/.config/systemd/user"
source_dir="$(cd "$(dirname "$0")" && pwd)"
timers=()
for name in birthday identity-cleanup leave-expiry medical-validation pharmacy-archive pharmacy-presence roxy-recovery weekly-payroll web-push medical-center pharmacy-spreadsheet; do
    source_unit="ems2-rust-$name"
    target="ems2-alta-$name"
    [[ -f "$units/$source_unit.service" && -f "$units/$source_unit.timer" ]] || exit 1
    install -Dm644 "$source_dir/roxwood.conf" "$units/$source_unit.service.d/hospital.conf"
    case "$name" in web-push|medical-center|pharmacy-spreadsheet) continue;; esac
    sed -e '/^Environment/d' -e 's|^WorkingDirectory=.*|WorkingDirectory=/mnt/project/ems2-alta\nEnvironmentFile=%h/.config/ems2-rust/alta.env|' \
        -e 's/^Description=/Description=Alta /' "$units/$source_unit.service" >"$units/$target.service"
    sed -e "s/$source_unit/$target/g" -e 's/^Description=/Description=Alta /' "$units/$source_unit.timer" >"$units/$target.timer"
    timers+=("$target.timer")
done
systemctl --user daemon-reload
systemctl --user enable --now "${timers[@]}"
