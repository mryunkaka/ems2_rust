#!/usr/bin/env python3
"""Audit interview history by verified identities. Never prints candidate data."""
import argparse
import collections
import datetime
import json
import os
from pathlib import Path
import subprocess

PARENTS = {
    "medical_applicants": ("ic_name", "citizen_id", "recruitment_type", "target_role",
                           "ga_batch", "motivation", "work_principle", "ic_phone"),
    "user_rh": ("full_name", "citizen_id", "unit_code"),
    "interview_criteria": ("code", "recruitment_type"),
}
CHILDREN = {
    "applicant_interview_question_responses": (
        ("applicant_id", "hr_id", "question_key"),
        ("question_category", "criterion_code", "question_text", "good_answer_guide", "bad_answer_guide", "score"),
        "updated_at"),
    "applicant_interview_scores": (("applicant_id", "hr_id", "criteria_id"), ("score", "notes"), "created_at"),
}
COLUMNS = {
    **{table: ("id", *fields) for table, fields in PARENTS.items()},
    **{table: ("id", *keys, *fields, "created_at", *(() if stamp == "created_at" else (stamp,)))
       for table, (keys, fields, stamp) in CHILDREN.items()},
    "applicant_interview_results": ("applicant_id",),
    "applicant_final_decisions": ("applicant_id",),
}


def normalized(value):
    return "" if value is None else str(value).strip().casefold()


def parent_mapping(source, target, fields):
    def signature(row):
        return tuple(normalized(row.get(field)) for field in fields)

    index = collections.defaultdict(list)
    for row in target:
        index[signature(row)].append(row["id"])
    frequencies = collections.Counter(signature(row) for row in source)
    mapping = {}
    for row in source:
        key = signature(row)
        if all(key[:2]) and frequencies[key] == 1 and len(index[key]) == 1:
            mapping[str(row["id"])] = str(index[key][0])
    return mapping


def reviewer_mapping(source, target):
    mapping = parent_mapping(source, target, PARENTS["user_rh"])
    source_citizens = collections.Counter(normalized(row.get("citizen_id")) for row in source)
    target_citizens = collections.Counter(normalized(row.get("citizen_id")) for row in target)
    target_ids = {str(row["id"]): row for row in target}
    for row in source:
        id_ = str(row["id"])
        citizen = normalized(row.get("citizen_id"))
        local = target_ids.get(id_)
        if (id_ not in mapping and local and citizen and source_citizens[citizen] == 1
                and target_citizens[citizen] == 1 and citizen == normalized(local.get("citizen_id"))):
            mapping[id_] = id_
    return mapping


def timestamp(value):
    try:
        return datetime.datetime.fromisoformat(str(value)).replace(tzinfo=None)
    except (ValueError, TypeError):
        return None


def audit(source, target):
    mappings = {table: parent_mapping(source[table], target[table], fields)
                for table, fields in PARENTS.items()}
    mappings["user_rh"] = reviewer_mapping(source["user_rh"], target["user_rh"])
    reviewed = {str(row["applicant_id"]) for table in (
        *CHILDREN, "applicant_interview_results", "applicant_final_decisions") for row in target[table]}
    results = {}
    for table, (keys, fields, stamp) in CHILDREN.items():
        counts = collections.Counter()
        changes = collections.Counter()

        def key(row):
            return tuple(str(row.get(field, "")) for field in keys)

        local = {key(row): row for row in target[table]}
        seen = set()
        for row in source[table]:
            mapped = dict(row)
            for field, parent in (("applicant_id", "medical_applicants"), ("hr_id", "user_rh"),
                                  ("criteria_id", "interview_criteria")):
                if field in keys:
                    mapped[field] = mappings[parent].get(str(row[field]))
            if any(mapped.get(field) is None for field in keys):
                counts["unverified_parent"] += 1
                continue
            k = key(mapped)
            seen.add(k)
            if k not in local:
                counts["source_only_with_local_history" if k[0] in reviewed else "source_only"] += 1
                continue
            existing = local[k]
            different = [field for field in fields if
                         str(row.get(field) if row.get(field) is not None else "") !=
                         str(existing.get(field) if existing.get(field) is not None else "")]
            if not different:
                counts["same"] += 1
                continue
            changes.update(different)
            left, right = timestamp(row.get(stamp)), timestamp(existing.get(stamp))
            status = ("source_newer" if left and right and left > right else
                      "local_newer" if left and right and right > left else "conflict")
            counts[status] += 1
        counts["local_only"] = len(local.keys() - seen)
        results[table] = {"counts": dict(counts), "different_fields": dict(changes)}
    return {"verified_parents": {table: len(mapping) for table, mapping in mappings.items()},
            "tables": results, "note": "Timestamp ordering is evidence for review, not permission to overwrite."}


def load_data(container):
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise ValueError("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], text=True))
    command = ["docker", "exec", "-i", container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    selects = [f"SELECT '{table}' AS name, coalesce(json_agg(x),'[]') AS rows "
               f"FROM (SELECT {','.join(columns)} FROM public.\"{table}\") x"
               for table, columns in COLUMNS.items()]
    sql = "BEGIN READ ONLY; SELECT json_object_agg(name,rows) FROM (" + " UNION ALL ".join(selects) + ") q; COMMIT;"
    output = subprocess.check_output(command, input=sql, text=True)
    return source, json.loads(output.strip())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    source, target = load_data(args.container)
    print(json.dumps(audit(source, target), indent=2))


if __name__ == "__main__":
    main()
