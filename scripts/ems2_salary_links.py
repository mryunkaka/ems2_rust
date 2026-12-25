"""Corroborate missing payroll links without changing source identifiers or amounts."""
from collections import Counter, defaultdict
from ems2_record_identity import normalized_citizen
from ems2_staff_identity import normalized

SALES_GROUPS = """WITH periods AS (
    SELECT DISTINCT unit_code, period_start, period_end FROM ems2_current_salary_snapshots
    WHERE source_medic_id IS NULL
)
SELECT coalesce(json_agg(g),'[]') FROM (
    SELECT p.*, t.source_medic_id,
        CASE WHEN count(t.local_medic_id)=count(*) AND count(DISTINCT t.local_medic_id)=1
             THEN min(t.local_medic_id) END AS medic_user_id,
        CASE WHEN count(DISTINCT lower(trim(t.medic_name)))=1 THEN min(t.medic_name) END AS medic_name,
        count(*) AS total_transaksi, sum(t.price) AS total_rupiah,
        sum(t.qty_bandage+t.qty_ifaks+t.qty_painkiller) AS total_item
    FROM periods p JOIN ems2_pharmacy_audit_sales t ON t.unit_code=p.unit_code
        AND t.created_at>=p.period_start AND t.created_at<p.period_end+1
    GROUP BY p.unit_code,p.period_start,p.period_end,t.source_medic_id
) g;"""


def confirmed_links(rows, groups, source_users, local_users):
    def account(user):
        return normalized(user["unit_code"]), normalized_citizen(user["citizen_id"]).upper()

    def period(row):
        return row["unit_code"], row["period_start"], row["period_end"]

    def totals(row):
        return period(row), row["total_transaksi"], row["total_item"], row["total_rupiah"]

    source = {int(u["id"]): account(u) for u in source_users}
    local = {int(u["id"]): account(u) for u in local_users}
    source_count, local_count = Counter(source.values()), Counter(local.values())
    candidates, history = defaultdict(list), defaultdict(list)
    occupied = set()
    for group in groups:
        candidates[totals(group)].append(group)
    for row in rows:
        if row["source_medic_id"] is not None:
            history[row["unit_code"], normalized(row["medic_name"])].append(row)
            occupied.add((period(row), row["source_medic_id"]))
    proposed = {}
    counts = Counter()
    for row in rows:
        if row["source_medic_id"] is not None or row["medic_user_id"] is not None:
            continue
        matches = candidates[totals(row)]
        if len(matches) != 1 or row["bonus_40"] != row["total_rupiah"] * 2 // 5:
            continue
        group = matches[0]
        sid, lid = group["source_medic_id"], group["medic_user_id"]
        name = normalized(row["medic_name"])
        if not name or name != normalized(group["medic_name"]) or (period(row), sid) in occupied:
            continue
        key = source.get(sid)
        if not key or not key[1] or key[0] != row["unit_code"] or local.get(lid) != key:
            continue
        if source_count[key] != 1 or local_count[key] != 1:
            continue
        other = history[row["unit_code"], name]
        if any((r["source_medic_id"], r["medic_user_id"]) != (sid, lid) for r in other):
            continue
        if not any(r["period_end"] < row["period_start"] or r["period_start"] > row["period_end"] for r in other):
            continue
        proposed[row["source_id"]] = period(row), lid
        counts[period(row), lid] += 1
    return {row_id: key[1] for row_id, key in proposed.items() if counts[key] == 1}
