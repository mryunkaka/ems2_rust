#!/usr/bin/env python3
"""Refresh read-only standard EMS2 snapshots from the local source database."""
import argparse
import collections
import datetime
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
from urllib.parse import parse_qs, quote, urlsplit
from ems2_clinical_fields import FIELDS
from ems2_record_identity import corrected_name, identity_status


def snapshot_changed(old, data, created):
    return (old is None or old["data"] != data or
            datetime.datetime.fromisoformat(old["source_created_at"]) !=
            datetime.datetime.fromisoformat(created))


def needs_initial_snapshot(record, existing):
    return record["provider"] != "medical_center" or existing is None


def removed_snapshots(existing, source):
    active = {record["id"] for record in source}
    removed = [row for source_id, row in existing.items() if source_id not in active]
    if removed and len(removed) > max(1, len(existing) * 0.2):
        raise SystemExit("Jumlah snapshot sumber turun signifikan; periksa sebelum menghapus")
    return removed


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--storage-root", default="storage/app/private")
    parser.add_argument("--unit", choices=("all", "roxwood", "alta"), default="all")
    args = parser.parse_args()
    for unit in (("roxwood", "alta") if args.unit == "all" else (args.unit,)):
        sync_unit(args, unit)


def sync_unit(args, unit):
    root = Path(os.environ["EMS2_SOURCE_ROOT"]).resolve()
    source = json.loads(subprocess.check_output(
        ["php", "scripts/audit-ems2-source-medical-records.php"], text=True,
        env={**os.environ, "EMS2_UNIT_CODE": unit}))
    if not source and unit == "roxwood":
        raise SystemExit("Ekspor Roxwood kosong; sinkronisasi dihentikan")
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        return subprocess.check_output(command, input=sql, text=True)

    snapshots = json.loads(query(f"""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT source_id,record_code,source_created_at::text AS source_created_at,data FROM medical_record_source_snapshots
         WHERE unit_code='{unit}') x;"""))
    existing = {r["source_id"]: r for r in snapshots}
    removed = removed_snapshots(existing, source)
    if not source and not existing:
        print(f"{unit}: tidak ada rekam sumber")
        return
    codes = {r["record_code"]: r["source_id"] for r in snapshots}
    if not source or len({r["id"] for r in source}) != len(source):
        raise SystemExit("Ekspor sumber kosong atau ID duplikat")
    file_kind = runpy.run_path("scripts/copy-ems2-medical-record-attachments.py")["kind"]
    report_text = runpy.run_path("scripts/audit-ems2-medical-records.py")["text"]
    storage = Path(args.storage_root).resolve()
    changes, counts = [], collections.Counter()
    differences = collections.Counter()

    for record in source:
        old = existing.get(record["id"])
        if not needs_initial_snapshot(record, old):
            counts["medical_center_existing"] += 1
            continue
        if record["provider"] == "medical_center":
            counts["medical_center_new"] += 1
        cells = record["cells"]
        if len(cells) != 10 or not cells[1]:
            counts["invalid"] += 1
            continue
        if cells[1] in codes and codes[cells[1]] != record["id"]:
            counts["code_conflict"] += 1
            continue
        normalize = lambda value: " ".join(str(value or "").split())
        identity = identity_status(old, cells[1], [cells[2], cells[4]]) if old else "same"
        if identity == "conflict":
            counts["identity_conflict"] += 1
            continue
        data = dict(old["data"]) if old else {}
        if identity == "name_corrected":
            data = corrected_name(data, cells[2])
            counts["name_corrected"] += 1
        patient = record["patient"]
        labels = ["Nama Pasien", "Citizen ID", "Tanggal Lahir", "Jenis Kelamin",
                  "No HP", "Alamat", "Status Pasien"]
        team = []
        for person in record["team"]:
            match = next((p for p in data.get("team", [])
                          if p["role"] == person["role"] and p["name"] == person["name"]), {})
            team.append({**match, **person, "citizen_id": person.get("citizen_id") or match.get("citizen_id", "")})
        groups = []
        paths = record["documents"]
        for label, values in [("KTP", [paths["ktp"]] if paths["ktp"] else []),
                              ("Foto MRI/CT Scan/USG/Dll", paths["images"])]:
            urls = ["/ajax/secure_file.php?path=" + quote(p, safe="") for p in values if p]
            if urls:
                groups.append({"label": label, "urls": urls})
        previous_attachments = {}
        offset = 0
        for group in data.get("document_groups", []):
            for url in group["urls"]:
                attachments = data.get("attachments", [])
                if offset < len(attachments):
                    previous_attachments[tuple(parse_qs(urlsplit(url).query).get("path", []))] = attachments[offset]
                offset += 1
        attachments = []
        for group in groups:
            for url in group["urls"]:
                path = parse_qs(urlsplit(url).query)["path"][0]
                prior = previous_attachments.get((path,))
                if prior and prior.get("status") == "copied" and prior.get("path"):
                    attachments.append({**prior, "label": group["label"]})
                    continue
                attachment = {"label": group["label"], "path": None, "status": "source_unavailable"}
                candidate = (root / path).resolve()
                if (path.startswith("storage/") and candidate.is_relative_to(root / "storage")
                        and candidate.is_file() and candidate.stat().st_size <= 10 * 1024 * 1024):
                    content = candidate.read_bytes()
                    ext = file_kind(content)
                    if ext and len(content) <= 10 * 1024 * 1024:
                        relative = Path("medical_records/source") / (hashlib.sha256(content).hexdigest() + "." + ext)
                        if args.apply:
                            destination = storage / relative
                            destination.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
                            if not destination.exists():
                                with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as temp:
                                    temp.write(content)
                                    temporary = temp.name
                                os.replace(temporary, destination)
                        attachment.update(path=str(relative), status="copied")
                attachments.append(attachment)
        created = datetime.datetime.fromisoformat(record["created_at"]).isoformat()
        meta = dict(data.get("meta", []))
        meta.update({"Dibuat": datetime.datetime.fromisoformat(created).strftime("%d %b %Y %H:%M"),
                     "Dokter DPJP": cells[6], "Jenis Operasi": cells[9].split(" ", 1)[0], "Scope": "Standard"})
        info = [[label, str(value) if value else "-"] for label, value in zip(labels, patient)]
        sides = [[label, value] for label, value in zip(
            ["Dokter DPJP", "Asisten Operasi", "Diinput Oleh"],
            [cells[6], cells[7], cells[8].removesuffix(" Input dokumen")])]
        report = record["fields"].get("medical_result_html") or ""
        data["clinical_fields"] = {key: record["fields"][key] for key in FIELDS
                                   if record["fields"].get(key) is not None}
        report_hash = hashlib.sha256(report.encode()).hexdigest()
        if old:
            before = data.get("cells", [])
            normalized = lambda value: " ".join(str(value or "").split())
            if any(normalized(a) != normalized(b) for a, b in zip(before[:10], cells)):
                data["cells"] = [b if i not in (1, 2, 4) and normalized(a) != normalized(b) else a
                                 for i, (a, b) in enumerate(zip(before[:10], cells))] + before[10:]
                data["meta"] = list(map(list, meta.items()))
                data["sides"] = sides
                data["team"] = team
            if (data.get("source_report_hash") and data["source_report_hash"] != report_hash) or \
                    report_text(data.get("report_html")) != report_text(report):
                data["report_html"] = report
            if [normalized(v) for _, v in data.get("info", [])[:7]] != [normalized(v) for _, v in info]:
                data["info"] = info + data.get("info", [])[7:]
            if data.get("team") != team:
                data["team"] = team
            old_paths = [parse_qs(urlsplit(url).query).get("path", [])
                         for group in data.get("document_groups", []) for url in group["urls"]]
            new_paths = [parse_qs(urlsplit(url).query).get("path", [])
                         for group in groups for url in group["urls"]]
            if old_paths != new_paths:
                data.update(document_groups=groups, documents=[g["label"] for g in groups],
                            attachments=attachments)
        else:
            data.update(source_id=record["id"], cells=cells, meta=list(map(list, meta.items())),
                        info=info, blocks=[], sides=sides, team=team, report_html=report,
                        document_groups=groups, documents=[g["label"] for g in groups],
                        attachments=attachments, identity_match=True)
            if record["provider"] == "medical_center":
                data["source_provider"] = "medical_center"
        data["source_report_hash"] = report_hash
        data.pop("detail_error", None)
        if not snapshot_changed(old, data, created):
            counts["unchanged"] += 1
        else:
            counts["update" if old else "insert"] += 1
            if old:
                for key in data.keys() | old["data"].keys():
                    if data.get(key) != old["data"].get(key):
                        differences[key] += 1
                for index, (before, after) in enumerate(zip(old["data"].get("cells", []), cells)):
                    if before != after:
                        differences["cells_" + str(index)] += 1
            changes.append({"id": record["id"], "code": cells[1], "created": created,
                            "data": data, "old": old["data"] if old else None,
                            "old_created": old["source_created_at"] if old else None})

    counts["removed"] = len(removed)
    print(unit, dict(counts))
    print("Bidang berubah", dict(differences))
    if not args.apply or not (changes or removed):
        return
    backup_dir = storage / "migration-backups"
    backup_dir.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.NamedTemporaryFile(mode="w", dir=backup_dir, prefix="standard-snapshots-", suffix=".json", delete=False) as backup:
        json.dump({"changes": changes, "removed": removed}, backup, ensure_ascii=False)
    print(apply_changes(query, unit, changes, removed).strip())


def apply_changes(query, unit, changes, removed=()):
    if unit not in ("roxwood", "alta"):
        raise ValueError("Unit tidak valid")
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    removed_payload = json.dumps(removed, ensure_ascii=True).replace("'", "''")
    return query(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(837219);
        CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
          AS x(id integer,code text,created text,data jsonb,old jsonb,old_created text);
        WITH updated AS (UPDATE medical_record_source_snapshots s SET data=i.data,
          source_created_at=i.created::timestamp,captured_at=now()
          FROM incoming i WHERE s.unit_code='{unit}' AND s.source_id=i.id AND s.record_code=i.code
          AND s.data=i.old AND s.source_created_at=i.old_created::timestamp
          RETURNING s.source_id) SELECT 'updated ' || count(*) FROM updated;
        WITH inserted AS (INSERT INTO medical_record_source_snapshots
          (unit_code,source_id,record_code,source_created_at,data)
          SELECT '{unit}',id,code,created::timestamp,data FROM incoming WHERE old IS NULL
          ON CONFLICT (unit_code,source_id) DO NOTHING RETURNING source_id)
          SELECT 'inserted ' || count(*) FROM inserted;
        WITH deleted AS (DELETE FROM medical_record_source_snapshots s
          USING jsonb_to_recordset('{removed_payload}'::jsonb)
            AS r(source_id integer,record_code text,source_created_at text,data jsonb)
          WHERE s.unit_code='{unit}' AND s.source_id=r.source_id AND s.record_code=r.record_code
            AND s.source_created_at=r.source_created_at::timestamp AND s.data=r.data
          RETURNING s.source_id) SELECT 'removed ' || count(*) FROM deleted;
        COMMIT;""")


if __name__ == "__main__":
    main()
