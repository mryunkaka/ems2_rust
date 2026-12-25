#!/usr/bin/env python3
"""Compare medical integration cache identities and content without printing patient data."""
import argparse
import collections
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess

FIELDS = ("remote_event_at", "remote_created_at", "remote_updated_at", "patient_name",
          "record_payload_json", "payload_hash", "sync_state", "last_pulled_at")


def identity(row):
    return tuple(str(row.get(k) or "").strip().casefold() for k in ("provider", "hospital_code")) + (
        str(row.get("remote_record_id") or "").strip(),)


def normalized(field, value):
    if value is None:
        return None
    if field == "record_payload_json":
        try:
            return json.loads(value)
        except (ValueError, TypeError):
            return value
    if field.endswith("_at"):
        try:
            return datetime.datetime.fromisoformat(str(value)).replace(tzinfo=None)
        except ValueError:
            return value
    return value


def payload_valid(row):
    raw = row.get("record_payload_json")
    if not isinstance(raw, str):
        return False
    try:
        payload = json.loads(raw)
    except ValueError:
        return False
    return (isinstance(payload, dict)
            and str(payload.get("id")) == str(row.get("remote_record_id"))
            and hashlib.sha256(raw.encode()).hexdigest() == row.get("payload_hash"))


def payload_provenance(source, target):
    if normalized("record_payload_json", source.get("record_payload_json")) == normalized(
            "record_payload_json", target.get("record_payload_json")):
        return "equal"
    left = normalized("remote_updated_at", source.get("remote_updated_at"))
    right = normalized("remote_updated_at", target.get("remote_updated_at"))
    if isinstance(left, datetime.datetime) and isinstance(right, datetime.datetime):
        if left < right:
            return "local_newer"
        if left > right:
            return "source_newer"
        return "equal_timestamp"
    return "unknown_timestamp"


def payload_fields(source, target):
    left = normalized("record_payload_json", source.get("record_payload_json"))
    right = normalized("record_payload_json", target.get("record_payload_json"))
    if not isinstance(left, dict) or not isinstance(right, dict):
        return []
    return sorted(key for key in left.keys() | right.keys()
                  if key not in left or key not in right or left[key] != right[key])


def payload_difference_paths(source, target):
    """Report structural field paths only, counting each path once per record."""
    left = normalized("record_payload_json", source.get("record_payload_json"))
    right = normalized("record_payload_json", target.get("record_payload_json"))
    paths = set()

    def visit(a, b, path):
        if a == b:
            return
        if isinstance(a, dict) and isinstance(b, dict):
            for key in a.keys() | b.keys():
                child = f"{path}.{key}" if path else key
                if key not in a or key not in b:
                    paths.add(child)
                else:
                    visit(a[key], b[key], child)
        elif isinstance(a, list) and isinstance(b, list):
            if len(a) != len(b):
                paths.add(f"{path}.length")
            for first, second in zip(a, b):
                visit(first, second, f"{path}[]")
        else:
            paths.add(path)

    visit(left, right, "")
    return paths


def membership_evidence(source, target):
    def staff_ids(row):
        if not payload_valid(row):
            return None
        members = json.loads(row["record_payload_json"]).get("members")
        if not isinstance(members, list):
            return None
        ids = set()
        for member in members:
            staff = member.get("staff_id") if isinstance(member, dict) else None
            if type(staff) not in (str, int) or (type(staff) is int and staff <= 0):
                return None
            key = str(staff).strip()
            if not key or key == "0" or key in ids:
                return None
            ids.add(key)
        return ids

    left, right = staff_ids(source), staff_ids(target)
    if left is None or right is None:
        return "ambiguous"
    if left == right:
        return "same_staff"
    if left > right:
        return "source_superset"
    if left < right:
        return "target_superset"
    return "different_staff"


def check_member_pairs(source, target, directory, counts):
    unit = identity(source)[1]
    by_staff, by_member = {}, {}
    sides = []
    conflict = False
    for row in (source, target):
        seen = set()
        for member in json.loads(row["record_payload_json"])["members"]:
            staff = str(member["staff_id"]).strip().upper()
            mid = member.get("id")
            if type(mid) is not int or mid <= 0 or staff in seen:
                return "ambiguous"
            seen.add(staff)
            if by_staff.setdefault(staff, mid) != mid or by_member.setdefault(mid, staff) != staff:
                conflict = True
        sides.append(seen)
    for label, changed in (("source", sides[0] - sides[1]), ("target", sides[1] - sides[0])):
        for staff in changed:
            matches = directory[unit, staff]
            status = "unique" if matches == 1 else "missing" if matches == 0 else "ambiguous"
            counts[f"{label}_{status}"] += 1
    return "conflicting_pair" if conflict else "consistent_pairs"


def membership_freshness(source, target):
    """Compare cache timestamps without deciding which membership is authoritative."""
    differences = []
    for field in ("last_pulled_at", "updated_at"):
        try:
            left = datetime.datetime.fromisoformat(str(source.get(field)))
            right = datetime.datetime.fromisoformat(str(target.get(field)))
            differences.append((right - left).total_seconds())
        except (ValueError, TypeError):
            return "unknown"
    if min(differences) > 0:
        return "target_newer"
    if max(differences) < 0:
        return "source_newer"
    return "mixed_or_tied"


def compare(source, target, directory=None):
    def index(rows):
        result = collections.defaultdict(list)
        for row in rows:
            result[identity(row)].append(row)
        return result
    left, right = index(source), index(target)
    differences = collections.Counter()
    provenance = collections.Counter()
    same_time = collections.Counter()
    membership = collections.Counter()
    freshness = collections.Counter()
    pairs = collections.Counter()
    changed_staff = collections.Counter()
    staff_index = collections.Counter(
        (r["unit"].strip().casefold(), r["staff"].strip().upper()) for r in directory or []
        if r.get("unit") and r.get("staff")
    )
    team_names = {"creator.name", "dpjp.name", "members[].name"}
    team_fields = team_names | {"members.length", "members[].id", "members[].staff_id"}
    states = collections.Counter()
    invalid = collections.Counter()
    payload_differences = collections.Counter()
    difference_paths = collections.Counter()
    matched = missing = ambiguous = 0
    for key, rows in left.items():
        candidates = right.get(key, [])
        if len(rows) != 1 or len(candidates) > 1 or not all(key):
            ambiguous += len(rows)
        elif not candidates:
            missing += 1
        else:
            matched += 1
            source_row, target_row = rows[0], candidates[0]
            origin = payload_provenance(source_row, target_row)
            provenance[origin] += 1
            payload_differences.update(payload_fields(source_row, target_row))
            paths = payload_difference_paths(source_row, target_row)
            difference_paths.update(paths)
            if origin == "equal_timestamp":
                if paths and paths <= team_names:
                    same_time["team_names_only"] += 1
                elif paths and paths <= team_fields:
                    same_time["team_membership"] += 1
                    evidence = membership_evidence(source_row, target_row)
                    membership[evidence] += 1
                    freshness[membership_freshness(source_row, target_row)] += 1
                    if directory is not None and evidence != "ambiguous":
                        pairs[check_member_pairs(source_row, target_row, staff_index, changed_staff)] += 1
                else:
                    same_time["other_fields"] += 1
            if source_row.get("sync_state") != target_row.get("sync_state"):
                states[f'{source_row.get("sync_state")} -> {target_row.get("sync_state")}'] += 1
            for label, row in (("source", source_row), ("target", target_row)):
                if not payload_valid(row):
                    invalid[label] += 1
            for field in FIELDS:
                if normalized(field, rows[0].get(field)) != normalized(field, candidates[0].get(field)):
                    differences[field] += 1
    return {"source": len(source), "target": len(target), "matched": matched, "missing": missing,
            "ambiguous": ambiguous, "target_only": sum(len(v) for k, v in right.items() if k not in left),
            "field_differences": dict(differences), "payload_provenance": dict(provenance),
            "equal_timestamp_changes": dict(same_time),
            "membership_evidence": dict(membership), "membership_freshness": dict(freshness),
            "member_id_evidence": dict(pairs), "changed_staff_directory": dict(changed_staff),
            "payload_field_differences": dict(payload_differences),
            "payload_path_differences": dict(sorted(difference_paths.items())),
            "state_changes": dict(states), "invalid_payloads": dict(invalid)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--snapshots", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], text=True))
    sql = "SELECT coalesce(json_agg(t),'[]') FROM (SELECT * FROM medical_record_integrations) t"
    target = json.loads(subprocess.check_output(
        ["docker", "exec", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"', "sh", sql], text=True))
    directory_sql = """SELECT coalesce(json_agg(t),'[]') FROM (
        SELECT coalesce(unit_code,'roxwood') AS unit, citizen_id AS staff
        FROM user_rh WHERE nullif(trim(citizen_id),'') IS NOT NULL) t"""
    directory = json.loads(subprocess.check_output(
        ["docker", "exec", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"', "sh", directory_sql], text=True))
    result = compare(source, target, directory)
    if args.snapshots:
        snapshot_sql = "SELECT coalesce(json_agg(source_data),'[]') FROM ems2_medical_integration_source_snapshots"
        snapshots = json.loads(subprocess.check_output(
            ["docker", "exec", args.container, "sh", "-c",
             'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"', "sh", snapshot_sql], text=True))
        stored = {str(row["id"]): row for row in snapshots}
        result["source_snapshots"] = len(snapshots)
        result["missing_or_different_snapshots"] = sum(stored.get(str(row["id"])) != row for row in source)
    print(json.dumps(result, indent=2))
    provenance = result["payload_provenance"]
    return int(bool(result["missing"] or result["ambiguous"] or result["invalid_payloads"]
                    or any(provenance.get(key, 0) for key in ("source_newer", "equal_timestamp", "unknown_timestamp"))
                    or result.get("missing_or_different_snapshots")))


if __name__ == "__main__":
    raise SystemExit(main())
