"""Recover missing Medical Center detail snapshots from the authorized EMS2 database.
Run from the repository root with EMS2_SOURCE_ROOT set. Dry run unless --apply is supplied.
"""

import argparse
import datetime
import html
import json
import os
import pathlib
import subprocess


def pg(sql):
    return subprocess.run(
        [
            "docker",
            "exec",
            "-i",
            "ems2-rust-postgres",
            "sh",
            "-c",
            'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq',
        ],
        input=sql,
        text=True,
        capture_output=True,
        check=True,
    ).stdout


def val(v):
    return str(v or "-")


def date(v):
    if not v:
        return "-"
    return datetime.datetime.fromisoformat(v).strftime("%d %b %Y %H:%M")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(
        pg(
            "SELECT coalesce(json_agg(x),'[]') FROM (SELECT source_id,record_code,data FROM medical_record_source_snapshots WHERE unit_code='roxwood' AND data->>'detail_error' IS NOT NULL ORDER BY source_id) x;"
        )
    )
    if not rows:
        print("Tidak ada detail tertunda")
        return
    source = json.loads(
        subprocess.run(
            [
                "php",
                str(
                    pathlib.Path(__file__).with_name(
                        "read-ems2-medical-center-details.php"
                    )
                ),
            ],
            input=json.dumps([r["source_id"] for r in rows]),
            text=True,
            capture_output=True,
            check=True,
        ).stdout
    )
    updates = []

    for row, s in zip(rows, source, strict=True):
        d = row["data"]
        cells = d["cells"]
        if (
            row["source_id"] != s["id"]
            or row["record_code"] != s["code"]
            or " ".join(cells[2].split()) != " ".join(s["name"].split())
        ):
            raise ValueError("Identitas atau laporan tidak cocok")
        r = s["remote"]
        sections = [
            (
                "ANAMNESIS & RIWAYAT KESEHATAN",
                [
                    ("Anamnesis / Keluhan Utama", "remote_anamnesis"),
                    ("Diagnosis Utama", "remote_diagnosis"),
                    ("Riwayat Penyakit Dahulu", "remote_past_medical_history"),
                    ("Riwayat Penyakit Keluarga", "remote_family_history"),
                    ("Riwayat Alergi", "remote_allergy_history"),
                    ("Riwayat Pengobatan", "remote_medication_history"),
                ],
            ),
            (
                "PEMERIKSAAN FISIK & TTV (TANDA VITAL)",
                [
                    ("Keadaan Umum", "remote_general_condition"),
                    ("Kesadaran / GCS", "remote_gcs"),
                    ("Tekanan Darah", "remote_blood_pressure"),
                    ("Nadi", "remote_pulse"),
                    ("Respirasi (RR)", "remote_respiratory_rate"),
                    ("Suhu Body", "remote_temperature"),
                    ("Saturasi O2", "remote_oxygen_saturation"),
                    ("Golongan Darah", "patient_blood_type"),
                ],
            ),
            (
                "TINDAKAN / OPERASI",
                [
                    ("Nama Tindakan", "remote_operation_name"),
                    ("Waktu Mulai", "remote_operation_start_at"),
                    ("Waktu Selesai", "remote_operation_end_at"),
                    ("Langkah-Langkah Tindakan", "remote_operation_steps"),
                    ("Hasil Operasi", "remote_operation_result"),
                ],
            ),
            (
                "MANAJEMEN ANESTESI & TABLE SCORE",
                [
                    ("Jenis Anestesi", "remote_anesthesia_type"),
                    ("Petugas Anestesi", "remote_anesthesia_officer"),
                    ("Obat Pra-Operasi", "remote_preop_medications"),
                    (
                        "Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)",
                        "remote_postop_medications",
                    ),
                    (
                        "SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)",
                        "remote_aldrete",
                    ),
                ],
            ),
            (
                "PENUNJANG, OBAT & SARAN ANJURAN",
                [
                    ("Hasil Laboratorium", "remote_laboratory_result"),
                    ("Hasil Radiologi / X-Ray", "remote_radiology_result"),
                    ("Saran dan Anjuran Dokter", "remote_postop_advice"),
                ],
            ),
        ]
        if not any(r.get(key) for _, fields in sections for _, key in fields):
            raise ValueError("Detail klinis kosong")
        report = "".join(
            "<h2>"
            + html.escape(title)
            + "</h2>"
            + "".join(
                "<p><strong>"
                + html.escape(label)
                + "</strong></p><p>"
                + html.escape(str(r.get(key) or "-")).replace("\n", "<br>")
                + "</p>"
                for label, key in fields
            )
            for title, fields in sections
        )
        report += (
            "<p><strong>Obat-Obatan Post Operasi</strong></p><p>"
            + html.escape(s["medications"]).replace("\n", "<br>")
            + "</p>"
        )
        if not report.strip():
            raise ValueError("Laporan kosong")
        team = [
            {
                "role": "Dokter DPJP",
                "name": val(s["remote_doctor"] or s["doctor"]),
                "citizen_id": "",
            }
        ]
        team += [
            {
                "role": "Asisten Operasi",
                "name": val(a["name"]),
                "citizen_id": a["citizen_id"],
            }
            for a in s["remote_team"]
        ]
        team += [
            {"role": "Diinput Oleh", "name": val(s["remote_creator"]), "citizen_id": ""}
        ]
        meta = [
            ["Dibuat", date(s["created"])],
            ["Dokter DPJP", val(s["remote_doctor"] or s["doctor"])],
            ["Jenis Operasi", "Mayor" if s["type"] == "major" else "Minor"],
        ]
        if s["operation"]:
            meta.append(["REKAM MEDIS", s["operation"]])
        meta.append(["Scope", "Medical Center · Read-only"])
        info = [
            [label, val(s.get(key))]
            for label, key in [
                ("Nama Pasien", "name"),
                ("Citizen ID", "unused"),
                ("Tanggal Lahir", "dob"),
                ("Jenis Kelamin", "gender"),
                ("No HP", "phone"),
                ("Alamat", "address"),
                ("Status Pasien", "status"),
            ]
        ]
        info[1][1] = cells[4] or "-"
        sides = [
            ["Dokter DPJP", val(s["remote_doctor"] or s["doctor"])],
            ["Asisten Operasi", ", ".join(a["name"] for a in s["remote_team"]) or "-"],
            ["Diinput Oleh", val(s["remote_creator"])],
        ]
        attachments = [
            {"label": label, "status": "unavailable", "path": None}
            for label, present in [
                ("KTP", s["ktp"]),
                ("Foto MRI/CT Scan/USG/Dll", s["support"]),
            ]
            if present
        ]
        new = {
            **d,
            "meta": meta,
            "info": info,
            "blocks": [],
            "sides": sides,
            "team": team,
            "documents": ["KTP", "Foto MRI/CT Scan/USG/Dll"],
            "report_html": report,
            "identity_match": True,
            "attachments": attachments,
        }
        new.pop("detail_error", None)
        updates.append(
            {"id": row["source_id"], "code": row["record_code"], "old": d, "new": new}
        )
    print("Detail cocok:", len(updates))
    if not args.apply:
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    p = backup / (
        "medical-details-"
        + datetime.datetime.now().strftime("%Y%m%d%H%M%S%f")
        + ".json"
    )
    with os.fdopen(os.open(p, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as f:
        json.dump(rows, f)
    payload = json.dumps(updates, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
    CREATE TEMP TABLE repair ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb) AS x(id integer,code text,old jsonb,new jsonb);
    DO $repair$ DECLARE n integer; BEGIN
    UPDATE medical_record_source_snapshots s SET data=r.new,captured_at=CURRENT_TIMESTAMP FROM repair r WHERE s.unit_code='roxwood' AND s.source_id=r.id AND s.record_code=r.code AND s.data=r.old;
    GET DIAGNOSTICS n = ROW_COUNT;
    IF n != (SELECT count(*) FROM repair) THEN RAISE EXCEPTION 'Snapshot berubah'; END IF;
    END $repair$; COMMIT;"""
    pg(sql)
    print("Snapshot diperbarui, cadangan privat tersimpan")


if __name__ == "__main__":
    main()
