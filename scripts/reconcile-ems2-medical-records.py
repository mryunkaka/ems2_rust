#!/usr/bin/env python3
"""Insert only unambiguous missing EMS2 records. Existing clinical rows are never overwritten."""
import argparse
import collections
import datetime
import html
import json
import re
import subprocess
from ems2_clinical_fields import FIELDS

CLINICAL_LIMITS = {
    "patient_blood_type": 20, "remote_general_condition": 255,
    "remote_gcs": 100, "remote_blood_pressure": 100, "remote_pulse": 100,
    "remote_respiratory_rate": 100, "remote_temperature": 100, "remote_oxygen_saturation": 100,
    "remote_operation_name": 500, "remote_operation_start_at": 100, "remote_operation_end_at": 100,
    "remote_anesthesia_type": 255, "remote_anesthesia_officer": 255,
}

def norm(value):
    return " ".join((value or "").casefold().split())


def literal(value):
    return json.dumps(value, ensure_ascii=True).replace("'", "''")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True)
    parser.add_argument("--docker-container", required=True)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--repair-creators", action="store_true", help="Isi pencatat kosong pada rekam sumber yang cocok")
    parser.add_argument("--check", action="store_true", help="Uji transaksi lalu rollback")
    parser.add_argument("--track-imports", action="store_true", help="Catat impor standar otomatis")
    args = parser.parse_args()
    with open(args.input) as source:
        data = json.load(source)
    unit = data["unit"]
    if unit not in ("roxwood", "alta"):
        raise ValueError("Unit tidak valid")
    command = ["docker", "exec", "-i", args.docker_container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']

    def query(sql):
        return subprocess.check_output(command, input=sql.encode()).decode().strip()

    users = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code FROM user_rh) x;"""))
    existing = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT record_code FROM medical_records WHERE record_code IS NOT NULL) x;"""))
    codes = {r["record_code"] for r in existing}
    ids, names = collections.defaultdict(list), collections.defaultdict(list)
    for user in users:
        if norm(user["unit_code"] or "roxwood") != unit:
            continue
        if user["citizen_id"]:
            ids[norm(user["citizen_id"])].append(user["id"])
        names[norm(user["full_name"])].append(user["id"])

    if args.repair_creators:
        repairs = []
        for record in data["records"]:
            if not record.get("identity_match"):
                continue
            creators = [p for p in record.get("team", []) if p["role"] == "Diinput Oleh"]
            matches = names.get(norm(creators[0]["name"]), []) if len(creators) == 1 else []
            if len(matches) == 1:
                repairs.append({"source_id": str(record["source_id"]), "code": record["cells"][1].split()[0],
                                "creator": matches[0]})
        if not (args.apply or args.check):
            print("Kandidat pencatat", len(repairs))
            return
        payload = literal(repairs)
        sql = f"""SET standard_conforming_strings=on; BEGIN;
        WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
          AS x(source_id text,code text,creator integer)),
        updated AS (UPDATE medical_records r SET created_by=i.creator FROM incoming i
          WHERE r.source_provider='ems2' AND r.source_hospital='{unit}'
          AND r.remote_record_id=i.source_id AND r.record_code=i.code AND r.created_by IS NULL
          RETURNING r.id) SELECT 'Updated ' || count(*) FROM updated;
        {'COMMIT' if args.apply else 'ROLLBACK'};"""
        result = query(sql)
        print(next((line for line in result.splitlines() if line.startswith("Updated ")), "Jumlah tidak tersedia"))
        return

    def resolve(person):
        citizen = re.sub(r"^(Citizen ID|Staff ID):\s*", "", person.get("citizen_id") or "", flags=re.I)
        if args.track_imports and not citizen:
            return None
        matches = ids[norm(citizen)] if citizen else names[norm(person.get("name"))]
        return matches[0] if len(matches) == 1 else None

    pending, skipped = [], collections.Counter()
    for record in data["records"]:
        cells = record["cells"]
        code = cells[1].split()[0]
        if code in codes:
            skipped["already_exists"] += 1
            continue
        if not record.get("identity_match"):
            skipped["identity_mismatch"] += 1
            continue
        info, meta = dict(record["info"]), dict(record["meta"])
        team = record.get("team", [])
        doctors = [resolve(p) for p in team if p["role"] == "Dokter DPJP"]
        assistants = [resolve(p) for p in team if p["role"] == "Asisten Operasi"]
        assistant_people = [p for p in team if p["role"] == "Asisten Operasi"]
        if len(doctors) != 1 or not doctors[0] or (not assistants and cells[7].strip() not in ("", "-", "—")) or any(
                not p["name"].strip() or p["name"].strip() in ("-", "—") for p in assistant_people):
            skipped["unresolved_team"] += 1
            continue
        resolved = [a for a in assistants if a is not None]
        if len(set(resolved)) != len(resolved):
            skipped["duplicate_assistant"] += 1
            continue
        creator_names = [names[norm(p["name"])] for p in team if p["role"] == "Diinput Oleh"]
        creator = creator_names[0][0] if len(creator_names) == 1 and len(creator_names[0]) == 1 else None
        if args.track_imports:
            creators = [p for p in team if p["role"] == "Diinput Oleh"]
            creator = resolve(creators[0]) if len(creators) == 1 else None
        operation = {"Mayor": "major", "Minor": "minor"}.get(meta.get("Jenis Operasi"))
        if not operation:
            skipped["unknown_operation"] += 1
            continue
        try:
            created = (datetime.datetime.fromisoformat(record["source_created_at"]).isoformat()
                       if record.get("source_created_at") else
                       datetime.datetime.strptime(meta["Dibuat"], "%d %b %Y %H:%M").isoformat())
        except (KeyError, ValueError):
            skipped["invalid_date"] += 1
            continue
        gender = info.get("Jenis Kelamin")
        gender = gender if gender in ("Laki-laki", "Perempuan") else None
        dob = info.get("Tanggal Lahir")
        try:
            dob = datetime.date.fromisoformat(dob).isoformat()
        except (ValueError, TypeError):
            dob = None
        operation_name = re.sub(r"^(Mayor|Minor)\s*[·:–-]?\s*", "", cells[9]).strip() or None
        if len(cells[2]) > 100 or len(cells[4]) > 50 or len(cells[3]) > 50 or (operation_name and len(operation_name) > 255):
            skipped["field_length"] += 1
            continue
        clinical = record.get("clinical_fields", {})
        if any(len(str(clinical.get(key) or "")) > limit for key, limit in CLINICAL_LIMITS.items()):
            skipped["clinical_field_length"] += 1
            continue
        report = record.get("report_html") or ""
        if not report:
            sections = record["info"][7:] + record.get("blocks", [])
            report = "".join("<h2>" + html.escape(label) + "</h2><p>" +
                             html.escape(value).replace("\n", "<br>") + "</p>"
                             for label, value in sections if isinstance(value, str) and value.strip())
        if not report and not any(isinstance(clinical.get(key), str)
                                  and clinical[key].strip() not in ("", "-", "—")
                                  for key in FIELDS if key.startswith("remote_")):
            skipped["empty_report"] += 1
            continue
        attachments = record.get("attachments", [])
        ktp = [a["path"] for a in attachments if a["status"] == "copied" and a["label"] == "KTP"]
        images = [a["path"] for a in attachments if a["status"] == "copied" and a["label"] != "KTP"]
        if any(not p.startswith("medical_records/source/") or ".." in p for p in ktp + images):
            raise ValueError("Path dokumen tidak valid")
        pending.append({
            "code": code, "source_id": str(record["source_id"]), "unit": unit, "name": cells[2],
            "citizen": cells[4], "occupation": cells[3], "dob": dob, "gender": gender,
            "phone": info.get("No HP"), "address": info.get("Alamat"), "patient_status": info.get("Status Pasien"),
            "blood_type": info.get("Golongan Darah") if len(info.get("Golongan Darah") or "") <= 20 else None,
            "report": report, "doctor": doctors[0], "assistants": resolved,
            "team": [{"user_id": uid, "name": person["name"], "citizen": person["citizen_id"]}
                     for uid, person in zip(assistants, assistant_people)],
            "creator": creator, "operation": operation,
            "operation_name": operation_name, "created": created, "ktp": ktp[0] if ktp else None,
            "images": images, "clinical": clinical
        })
        pending[-1]["blood_type"] = pending[-1]["clinical"].get("patient_blood_type") or pending[-1].get("blood_type")
        codes.add(code)
    print("Siap", len(pending), "dilewati", dict(skipped))
    if not (args.apply or args.check) or not pending:
        return
    payload = literal(pending)
    tracking_guard = """AND NOT EXISTS (SELECT 1 FROM ems2_standard_record_imports t
        WHERE t.unit_code=incoming.unit AND t.source_id=incoming.source_id::integer)""" if args.track_imports else ""
    tracking_insert = """INSERT INTO ems2_standard_record_imports (unit_code,source_id,record_code,disposition)
        SELECT i.unit,i.source_id::integer,i.code,'imported' FROM incoming i
        JOIN inserted a ON a.remote_record_id=i.source_id
        ON CONFLICT (unit_code,source_id) DO NOTHING;""" if args.track_imports else ""
    clinical_columns = ",".join(FIELDS[1:])
    clinical_values = ",".join(f"clinical->>'{field}'" for field in FIELDS[1:])
    sql = f"""SET standard_conforming_strings=on; BEGIN;
    SELECT pg_advisory_xact_lock(837220);
    CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
    AS x(code text,source_id text,unit text,name text,citizen text,occupation text,dob date,gender text,
      phone text,address text,patient_status text,blood_type text,report text,doctor integer,assistants jsonb,team jsonb,creator integer,
      operation text,operation_name text,created timestamp,ktp text,images jsonb,clinical jsonb);
    CREATE TEMP TABLE inserted ON COMMIT DROP AS
    WITH added AS (
      INSERT INTO medical_records (record_code,source_provider,source_hospital,remote_record_id,
        patient_name,patient_citizen_id,patient_occupation,patient_dob,patient_gender,patient_phone,
        patient_address,patient_status,patient_blood_type,medical_result_html,doctor_id,assistant_id,operasi_type,
        jenis_operasi,visibility_scope,created_by,created_at,updated_at,ktp_file_path,mri_file_path,{clinical_columns})
      SELECT code,'ems2',unit,source_id,name,citizen,occupation,dob,gender,phone,address,patient_status,blood_type,
        report,doctor,(assistants->>0)::integer,operation,operation_name,'standard',creator,created,created,
        ktp,images->>0,{clinical_values} FROM incoming WHERE true {tracking_guard}
      ON CONFLICT DO NOTHING RETURNING id,remote_record_id
    ) SELECT * FROM added;
    INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id,sort_order)
      SELECT a.id,(v.value->>'user_id')::integer,v.ordinality::integer FROM inserted a JOIN incoming i ON i.source_id=a.remote_record_id
      CROSS JOIN LATERAL jsonb_array_elements(i.team) WITH ORDINALITY v(value,ordinality)
      WHERE v.value->>'user_id' IS NOT NULL;
    INSERT INTO medical_record_unlinked_assistants (medical_record_id,full_name,citizen_id,sort_order)
      SELECT a.id,v.value->>'name',NULLIF(v.value->>'citizen',''),v.ordinality::integer
      FROM inserted a JOIN incoming i ON i.source_id=a.remote_record_id
      CROSS JOIN LATERAL jsonb_array_elements(i.team) WITH ORDINALITY v(value,ordinality)
      WHERE v.value->>'user_id' IS NULL;
    INSERT INTO medical_record_supporting_images (medical_record_id,file_path,sort_order)
      SELECT a.id,v.value,(v.ordinality-1)::integer FROM inserted a JOIN incoming i ON i.source_id=a.remote_record_id
      CROSS JOIN LATERAL jsonb_array_elements_text(i.images) WITH ORDINALITY v(value,ordinality) WHERE v.ordinality>1;
    {tracking_insert}
    SELECT 'Inserted ' || count(*) FROM inserted;
    {'COMMIT' if args.apply else 'ROLLBACK'};"""
    result = query(sql)
    print(next((line for line in result.splitlines() if line.startswith("Inserted ")), "Jumlah tidak tersedia"))


if __name__ == "__main__":
    main()
