#!/usr/bin/env python3
"""Audit the combined attendance history without changing records or printing identities."""
import argparse
import json
import subprocess


QUERY = """
WITH paired AS (
  SELECT w.id, s.source_id,
    w.session_end IS DISTINCT FROM s.session_end AS end_diff,
    w.duration_seconds::bigint IS DISTINCT FROM s.duration_seconds AS duration_diff,
    w.medic_name IS DISTINCT FROM s.medic_name AS name_diff,
    w.medic_jabatan IS DISTINCT FROM s.medic_jabatan AS position_diff
  FROM user_farmasi_sessions w JOIN ems2_work_session_snapshots s
    ON s.local_user_id=w.user_id AND s.session_start=w.session_start
), combined AS (
  SELECT local_user_id AS user_id, session_start, session_end, duration_seconds
    FROM ems2_work_session_snapshots WHERE local_user_id IS NOT NULL
  UNION ALL
  SELECT w.user_id,w.session_start,w.session_end,w.duration_seconds::bigint
    FROM user_farmasi_sessions w WHERE NOT EXISTS (
      SELECT 1 FROM ems2_work_session_snapshots s
      WHERE s.local_user_id=w.user_id AND s.session_start=w.session_start
    )
), ordered AS (
  SELECT *, max(session_end) OVER (PARTITION BY user_id ORDER BY session_start
    ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS previous_end
  FROM combined
)
SELECT json_build_object(
  'snapshot_rows', (SELECT count(*) FROM ems2_work_session_snapshots),
  'local_rows', (SELECT count(*) FROM user_farmasi_sessions),
  'paired_rows', (SELECT count(*) FROM paired),
  'local_only_rows', (SELECT count(*) FROM user_farmasi_sessions w WHERE NOT EXISTS (
    SELECT 1 FROM ems2_work_session_snapshots s WHERE s.local_user_id=w.user_id AND s.session_start=w.session_start)),
  'duplicate_snapshot_keys', (SELECT count(*) FROM (
    SELECT local_user_id,session_start FROM ems2_work_session_snapshots WHERE local_user_id IS NOT NULL
    GROUP BY 1,2 HAVING count(*)>1) d),
  'duplicate_local_keys', (SELECT count(*) FROM (
    SELECT user_id,session_start FROM user_farmasi_sessions GROUP BY 1,2 HAVING count(*)>1) d),
  'pair_differences', (SELECT json_build_object(
    'end', count(*) FILTER (WHERE end_diff), 'duration', count(*) FILTER (WHERE duration_diff),
    'name', count(*) FILTER (WHERE name_diff), 'position', count(*) FILTER (WHERE position_diff)) FROM paired),
  'conflicting_source_ids', coalesce((SELECT json_agg(source_id ORDER BY source_id) FROM paired
    WHERE end_diff OR duration_diff OR name_diff OR position_diff), '[]'::json),
  'source_duration_mismatch_ids', coalesce((SELECT json_agg(source_id ORDER BY source_id)
    FROM ems2_work_session_snapshots WHERE session_end IS NOT NULL AND
      abs(extract(epoch FROM (session_end-session_start))-coalesce(duration_seconds,0))>1), '[]'::json),
  'source_sessions_over_24h', (SELECT count(*) FROM ems2_work_session_snapshots WHERE duration_seconds>86400),
  'combined_overlapping_sessions', (SELECT count(*) FROM ordered WHERE session_start<previous_end)
);
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    result = subprocess.run(
        ["docker", "exec", "-i", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=QUERY, text=True, capture_output=True, check=True,
    )
    report = json.loads(result.stdout)
    print(json.dumps(report, indent=2))
    return int(bool(report["duplicate_snapshot_keys"] or report["duplicate_local_keys"]
                    or any(report["pair_differences"].values()) or report["source_duration_mismatch_ids"]))


if __name__ == "__main__":
    raise SystemExit(main())
