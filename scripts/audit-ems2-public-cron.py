#!/usr/bin/env python3
"""Audit public PHP entry points and scheduled EMS2 work against Rust routes and units."""
import argparse
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]

PUBLIC = {
    "index.php": ("GET", "POST"),
    "ga_recruitment.php": ("GET", "POST"),
    "recruitment_closed.php": ("GET",),
    "recruitment_done.php": ("GET",),
    "recruitment_form.php": ("GET",),
    "recruitment_form_assistant_manager.php": ("GET",),
    "recruitment_submit.php": ("POST",),
    "ai_test.php": ("GET",),
    "ai_test_submit.php": ("POST",),
    "surat_instansi.php": ("GET",),
    "pindah.php": ("GET",),
}
PUBLIC_HELPERS = {"realtime_chat_embed.php", "recruitment_gate.php"}
# Each source cron must have a corresponding deployed unit or a documented exclusion.
CRON = {
    "check_farmasi_online.php": ("pharmacy-presence",),
    "cleanup_farmasi_tables.php": ("pharmacy-archive",),
    "cron_cleanup_identity_temp.php": ("identity-cleanup",),
    "generate_weekly_salary.php": ("weekly-payroll",),
    "pull_medical_center_records.php": ("medical-center",),
    "send_birthday_evening_inbox.php": ("birthday",),
    "update_cuti_status.php": ("leave-expiry",),
    "test_idle_push_1menit.php": ("pharmacy-presence", "web-push"),
}
EXCLUDED_CRON = {
    "finalize_farmasi_quiz_weekly.php": "weekly quiz excluded",
    "test_push_cron.php": "diagnostic push test",
}
COMMANDS = {
    "pharmacy-presence": "pharmacy:check-presence",
    "pharmacy-archive": "pharmacy:archive-activity",
    "identity-cleanup": "identity:cleanup-temp",
    "weekly-payroll": "salary:generate-weekly",
    "medical-center": "sync:medical-center",
    "birthday": "birthdays:send-evening",
    "leave-expiry": "leave:expire",
    "web-push": "push:deliver",
}


def route_methods(text):
    return {(method.upper(), path) for method, path in re.findall(
        r'\.(get|post|put|patch|delete)\(\s*"([^"]+)"', text)}


def audit(source, root=ROOT):
    public_files = {p.name for p in (source / "public").glob("*.php")}
    cron_files = {p.name for p in (source / "cron").glob("*.php")}
    routes = route_methods((root / "src/routes/web.rs").read_text())
    errors = []
    for name in sorted(public_files - PUBLIC.keys() - PUBLIC_HELPERS):
        errors.append(f"Unclassified public file: {name}")
    for name, methods in PUBLIC.items():
        if name not in public_files:
            errors.append(f"Missing source public file: {name}")
        for method in methods:
            if (method, "/public/" + name) not in routes:
                errors.append(f"Missing route: {method} /public/{name}")
    for name in sorted(cron_files - CRON.keys() - EXCLUDED_CRON.keys()):
        errors.append(f"Unclassified cron: {name}")
    for name in CRON.keys() | EXCLUDED_CRON.keys():
        if name not in cron_files:
            errors.append(f"Missing source cron: {name}")
    units = sorted({unit for group in CRON.values() for unit in group})
    for unit in units:
        for suffix in ("service", "timer"):
            file = root / "deploy" / f"ems2-rust-{unit}.{suffix}"
            if not file.is_file():
                errors.append(f"Missing unit: {file.name}")
            elif suffix == "service":
                start = next((line for line in file.read_text().splitlines()
                              if line.startswith("ExecStart=")), "")
                if COMMANDS[unit] not in start:
                    errors.append(f"Unexpected ExecStart: {file.name}")
    return errors, units


def live_audit(units):
    errors = []
    for unit in units:
        timer = f"ems2-rust-{unit}.timer"
        service = f"ems2-rust-{unit}.service"
        for name, prop, expected in ((timer, "ActiveState", "active"),
                                     (service, "Result", "success"),
                                     (service, "ExecMainStatus", "0")):
            value = subprocess.check_output(
                ["systemctl", "--user", "show", name, "-p", prop, "--value"], text=True).strip()
            if value != expected:
                errors.append(f"{name} {prop}={value}")
        start = subprocess.check_output(
            ["systemctl", "--user", "show", service, "-p", "ExecStart", "--value"], text=True)
        if COMMANDS[unit] not in start:
            errors.append(f"{service} has unexpected live ExecStart")
        last_run = subprocess.check_output(
            ["systemctl", "--user", "show", service, "-p", "ExecMainStartTimestamp", "--value"], text=True).strip()
        if not last_run:
            errors.append(f"{service} has no recorded execution")
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--live", action="store_true", help="Check user systemd timers and last service results")
    args = parser.parse_args()
    errors, units = audit(args.source_root)
    if args.live:
        errors.extend(live_audit(units))
    print(json.dumps({"public_entry_points": len(PUBLIC), "public_helpers": len(PUBLIC_HELPERS),
                      "cron_mappings": len(CRON), "excluded_cron": EXCLUDED_CRON,
                      "units": len(units), "live_checked": args.live, "errors": errors}, indent=2))
    return bool(errors)


if __name__ == "__main__":
    raise SystemExit(main())
