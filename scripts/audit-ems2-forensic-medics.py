#!/usr/bin/env python3
"""Compare forensic staff display fields with EMS2 using verified identities."""
import argparse
from collections import Counter
from datetime import date, datetime
import json
import os
from pathlib import Path
import runpy
import subprocess
from zoneinfo import ZoneInfo

from ems2_forensic_medics import DOCUMENTS, fields
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
FIELDS = """id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_lahir_ic,no_hp_ic,
    position,batch,is_active,resigned_at,resign_reason,
    cuti_status,cuti_start_date,cuti_end_date,tanggal_masuk,tanggal_naik_paramedic,tanggal_naik_co_asst,
    tanggal_naik_dokter,tanggal_naik_dokter_spesialis,sertifikat_operasi_plastik,
    sertifikat_operasi_kecil,sertifikat_operasi_besar,sertifikat_class_paramedic,
    sertifikat_class_co_asst,file_visum,file_ktp,file_kta,file_skb"""


def projection(row, today):
    def present(field):
        return bool(str(row.get(field) or "").strip())

    def day(field):
        value = row.get(field)
        return date.fromisoformat(str(value)[:10]) if value else None

    position = row["position"]
    dates = {
        "paramedic": ("tanggal_naik_paramedic",),
        "co_asst": ("tanggal_naik_co_asst", "tanggal_naik_paramedic"),
        "general_practitioner": ("tanggal_naik_dokter", "tanggal_naik_co_asst"),
        "specialist": ("tanggal_naik_dokter_spesialis", "tanggal_naik_dokter"),
    }
    promotion = next((day(field) for field in (*dates.get(position, ()), "tanggal_masuk") if day(field)), None)
    start, end = day("cuti_start_date"), day("cuti_end_date")
    if int(row.get("is_active") or 0) != 1:
        status = "Resigned" if present("resigned_at") or present("resign_reason") else "Inactive"
    elif row.get("cuti_status") == "active" and start and end and start <= end and today < start:
        status = "Scheduled Leave"
    elif row.get("cuti_status") == "active" and start and end and start <= today <= end:
        status = "On Leave"
    else:
        status = "Available"
    requirements = [("KTP", "file_ktp"), ("KTA", "file_kta"), ("SKB", "file_skb")]
    if position != "trainee":
        requirements.append(("Class Paramedic", "sertifikat_class_paramedic"))
    if position in ("co_asst", "general_practitioner", "specialist"):
        requirements.append(("Class Co. Asst", "sertifikat_class_co_asst"))
    if position in ("general_practitioner", "specialist"):
        requirements.append(("Operasi Kecil", "sertifikat_operasi_kecil"))
    if position == "specialist":
        requirements.extend([("Operasi Besar", "sertifikat_operasi_besar"),
                             ("Operasi Plastik", "sertifikat_operasi_plastik"), ("Sertifikasi Visum", "file_visum")])
    return {
        "position": position, "batch": int(row.get("batch") or 0), "status": status,
        "promotion": promotion, "tenure": max((today - promotion).days, 0) if promotion else 0,
        "plastic": present("sertifikat_operasi_plastik"), "minor": present("sertifikat_operasi_kecil"),
        "major": present("sertifikat_operasi_besar"), "visum": present("file_visum"),
        "class": "Not Required" if position == "trainee" else "Completed" if present(
            "sertifikat_class_paramedic" if position == "paramedic" else "sertifikat_class_co_asst") else "Not Yet",
        "missing": tuple(label for label, field in requirements if not present(field)),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", required=True)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--dump", type=Path, help="Classify differences against the original SQL dump")
    args = parser.parse_args()
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-forensic-medics.php")],
        env={**os.environ, "EMS2_SOURCE_ROOT": args.source_root}, text=True))
    sql = f"""BEGIN READ ONLY; SELECT json_build_object(
        'users',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT {FIELDS} FROM user_rh) x),
        'snapshots',(SELECT coalesce(json_agg(s),'[]') FROM ems2_forensic_medics_snapshots s)); ROLLBACK;"""
    data = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'], input=sql, text=True))
    local = data["users"]
    snapshots = {int(row["local_id"]): row for row in data["snapshots"]}
    links = medic_links(source, local)
    by_id = {int(row["id"]): row for row in local}
    baseline = {}
    if args.dump:
        read_dump = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"]
        original = read_dump(args.dump, include_forensic=True)["forensic"]
        original_links = medic_links(original, local)
        baseline = {local_id: row for row in original
                    if (local_id := original_links.get(int(row["id"]))) is not None}
    differences = Counter()
    provenance = Counter()
    matched = 0
    today = datetime.now(ZoneInfo("Asia/Jakarta")).date()
    for row in source:
        target = by_id.get(links.get(int(row["id"])))
        if not target:
            continue
        matched += 1
        effective = dict(target)
        snapshot = snapshots.get(int(target["id"]))
        if snapshot:
            current_fields = fields(target)
            for key, value in snapshot["source_fields"].items():
                if key in current_fields and current_fields[key] == snapshot["local_fields"].get(key):
                    effective[key] = ("present" if value else None) if key in DOCUMENTS else value
        expected, actual = projection(row, today), projection(effective, today)
        original = projection(baseline[int(target["id"])], today) if int(target["id"]) in baseline else None
        for field in expected:
            if expected[field] == actual[field]:
                continue
            differences[field] += 1
            if args.dump:
                kind = ("no_verified_baseline" if original is None else
                        "source_changed" if actual[field] == original[field] else
                        "local_changed" if expected[field] == original[field] else "both_changed")
                provenance[kind] += 1
    print(json.dumps({"source": len(source), "matched": matched, "unresolved": len(source) - matched,
                      "display_differences": differences, "provenance": provenance}, indent=2))
    return bool(differences or matched != len(source))


if __name__ == "__main__":
    raise SystemExit(main())
