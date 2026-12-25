#!/usr/bin/env python3
"""Synchronize EMS2 cooperation inputs while preserving local edits and deletions."""
import argparse
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def postgres(container, sql):
    result = subprocess.run(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True,
    )
    if result.returncode:
        raise RuntimeError("Cooperation synchronization failed; inspect the database privately")
    return result.stdout


def synchronization_sql(rows, apply=False):
    ids = [int(row["id"]) for row in rows]
    if not ids or len(set(ids)) != len(ids):
        raise ValueError("Empty or duplicate source IDs")
    payload = json.dumps(rows, ensure_ascii=False).encode().hex()
    end = "COMMIT" if apply else "ROLLBACK"
    return f"""SET standard_conforming_strings=on; BEGIN;
    SELECT pg_advisory_xact_lock(1804202623) IS NOT NULL;
    CREATE TEMP TABLE incoming_cooperation ON COMMIT DROP AS
      SELECT * FROM jsonb_to_recordset(convert_from(decode('{payload}','hex'),'UTF8')::jsonb)
      AS x(id bigint,file_code text,title text,document_date date,document_time time,status text,
        description text,paid_at timestamp,paid_by bigint,created_by bigint,creator_name text,
        creator_citizen text,payer_name text,payer_citizen text,institution text,unit text,kta_path text);
    ALTER TABLE incoming_cooperation ADD PRIMARY KEY(id);
    DO $sync$
    DECLARE item record; link record; local_row record; incoming jsonb; current_data jsonb;
      merged jsonb; patch jsonb; conflicts text[]; institution_id bigint; creator integer;
      payer integer; input_id bigint; created_record_id bigint;
    BEGIN
      FOR item IN SELECT * FROM incoming_cooperation ORDER BY id LOOP
        SELECT CASE WHEN count(*)=1 THEN min(id) END INTO institution_id
          FROM general_affair_cooperations
          WHERE lower(trim(unit_code))=lower(trim(item.unit))
            AND lower(trim(institution_name))=lower(trim(item.institution));
        SELECT CASE WHEN count(*)=1 THEN min(id) END INTO creator FROM user_rh
          WHERE full_name=item.creator_name AND
            (nullif(trim(item.creator_citizen),'') IS NULL OR citizen_id=item.creator_citizen);
        payer := NULL;
        IF item.paid_by IS NOT NULL THEN
          SELECT CASE WHEN count(*)=1 THEN min(id) END INTO payer FROM user_rh
            WHERE full_name=item.payer_name AND
              (nullif(trim(item.payer_citizen),'') IS NULL OR citizen_id=item.payer_citizen);
        END IF;
        SELECT * INTO link FROM ems2_cooperation_input_source_links WHERE source_id=item.id FOR UPDATE;
        IF institution_id IS NULL OR (item.paid_by IS NOT NULL AND payer IS NULL) OR item.status IS NULL OR
          (item.kta_path IS NOT NULL AND (item.kta_path NOT LIKE 'storage/general_affair/%' OR item.kta_path LIKE '%..%')) OR
          item.status NOT IN ('draft','review','active','paid','archived') THEN
          IF FOUND THEN
            UPDATE ems2_cooperation_input_source_links SET conflict_fields=ARRAY['source_mapping'],
              source_deleted=false WHERE source_id=item.id;
          ELSE
            INSERT INTO ems2_cooperation_input_source_links(source_id,conflict_fields)
              VALUES(item.id,ARRAY['source_mapping']);
          END IF;
          CONTINUE;
        END IF;
        incoming := jsonb_build_object('code',item.file_code,'title',item.title,
          'date',item.document_date,'time',item.document_time,'status',item.status,'notes',item.description,
          'cooperation_id',institution_id,'unit',lower(trim(item.unit)),'paid_by',payer,'paid_at',item.paid_at,
          'kta_path',item.kta_path);
        IF link.source_id IS NULL OR (link.input_id IS NULL AND link.source_snapshot IS NULL) THEN
          IF creator IS NULL OR EXISTS(SELECT 1 FROM secretary_file_records WHERE file_code=item.file_code)
            OR EXISTS(SELECT 1 FROM general_affair_cooperation_inputs WHERE source_id=item.id OR code=item.file_code) THEN
            INSERT INTO ems2_cooperation_input_source_links(source_id,conflict_fields)
              VALUES(item.id,ARRAY['identity_mapping']) ON CONFLICT(source_id) DO UPDATE
                SET conflict_fields=excluded.conflict_fields,source_deleted=false;
            CONTINUE;
          END IF;
          INSERT INTO secretary_file_records(file_code,file_category,reference_number,title,counterparty_name,
            document_date,document_time,status,keywords,description,created_by,owner_division,paid_by,paid_at)
            VALUES(item.file_code,'cooperation','-',item.title,item.institution,item.document_date,item.document_time,
              item.status,'ga_cooperation_input,cooperation_id:'||institution_id,item.description,creator,
              'General Affair',payer,item.paid_at) RETURNING id INTO created_record_id;
          IF item.kta_path IS NOT NULL THEN
            INSERT INTO secretary_file_record_attachments(record_id,file_path,file_name,sort_order)
              VALUES(created_record_id,item.kta_path,'KTA',1);
          END IF;
          INSERT INTO general_affair_cooperation_inputs(source_id,code,unit_code,cooperation_id,document_at,
            input_by,input_by_name,setting_snapshot,quota_snapshot,medicine_total,status,notes,updated_by)
            VALUES(item.id,item.file_code,lower(trim(item.unit)),institution_id,
              item.document_date+coalesce(item.document_time,'00:00'::time),creator,item.title,'{{}}'::jsonb,
              '-',0,CASE WHEN item.status='draft' THEN 'pending' ELSE item.status END,item.description,payer)
            RETURNING id INTO input_id;
          INSERT INTO ems2_cooperation_input_source_links(source_id,input_id,source_snapshot)
            VALUES(item.id,input_id,incoming) ON CONFLICT(source_id) DO UPDATE
              SET input_id=excluded.input_id,source_snapshot=excluded.source_snapshot,
                conflict_fields='{{}}',source_deleted=false,synced_at=CURRENT_TIMESTAMP;
          CONTINUE;
        END IF;
        IF link.input_id IS NULL THEN
          UPDATE ems2_cooperation_input_source_links SET source_deleted=false,conflict_fields='{{}}'
            WHERE source_id=item.id;
          CONTINUE;
        END IF;
        SELECT i.id,i.code,i.unit_code,i.cooperation_id,i.updated_by AS input_updated_by,
          r.id AS record_id,r.title,r.document_date,r.keywords,
          r.document_time,r.status,r.description,r.paid_by,r.paid_at,
          (SELECT a.file_path FROM secretary_file_record_attachments a WHERE a.record_id=r.id
            AND a.file_name='KTA' ORDER BY a.sort_order,a.id LIMIT 1) AS kta_path
          INTO local_row FROM general_affair_cooperation_inputs i
          LEFT JOIN secretary_file_records r ON r.file_code=i.code AND r.file_category='cooperation'
            AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))
          WHERE i.id=link.input_id FOR UPDATE OF i;
        IF local_row.record_id IS NULL THEN
          UPDATE ems2_cooperation_input_source_links SET conflict_fields=ARRAY['shared_record_missing']
            WHERE source_id=item.id;
          CONTINUE;
        END IF;
        current_data := jsonb_build_object('code',local_row.code,'title',local_row.title,
          'date',local_row.document_date,'time',local_row.document_time,'status',local_row.status,
          'notes',local_row.description,'cooperation_id',local_row.cooperation_id,'unit',local_row.unit_code,
          'paid_by',local_row.paid_by,'paid_at',local_row.paid_at,'kta_path',local_row.kta_path);
        IF link.source_snapshot IS NULL THEN
          SELECT array_agg(key ORDER BY key) INTO conflicts FROM jsonb_each(incoming) e
            WHERE e.value IS DISTINCT FROM current_data->e.key;
          IF conflicts=ARRAY['cooperation_id'] AND local_row.input_updated_by IS NULL
            AND ('cooperation_id:'||institution_id::text)=ANY(string_to_array(coalesce(local_row.keywords,''),',')) THEN
            UPDATE general_affair_cooperation_inputs SET cooperation_id=institution_id,
              setting_snapshot='{{}}'::jsonb,quota_snapshot='-',medicine_total=0
              WHERE id=link.input_id;
            conflicts := NULL;
          END IF;
          UPDATE ems2_cooperation_input_source_links SET
            source_snapshot=CASE WHEN conflicts IS NULL THEN incoming ELSE NULL END,
            conflict_fields=coalesce(conflicts,'{{}}'::text[]),source_deleted=false WHERE source_id=item.id;
          CONTINUE;
        END IF;
        SELECT array_agg(key ORDER BY key) INTO conflicts FROM jsonb_each(incoming) e
          WHERE e.value IS DISTINCT FROM link.source_snapshot->e.key
            AND current_data->e.key IS DISTINCT FROM link.source_snapshot->e.key
            AND current_data->e.key IS DISTINCT FROM e.value;
        IF conflicts IS NOT NULL THEN
          UPDATE ems2_cooperation_input_source_links SET conflict_fields=conflicts,source_deleted=false
            WHERE source_id=item.id;
          CONTINUE;
        END IF;
        SELECT coalesce(jsonb_object_agg(key,value),'{{}}'::jsonb) INTO patch FROM jsonb_each(incoming) e
          WHERE e.value IS DISTINCT FROM link.source_snapshot->e.key;
        IF patch <> '{{}}'::jsonb THEN
          merged := current_data||patch;
          IF patch ? 'kta_path' THEN
            DELETE FROM secretary_file_record_attachments WHERE record_id=local_row.record_id AND file_name='KTA';
            IF merged->>'kta_path' IS NOT NULL THEN
              INSERT INTO secretary_file_record_attachments(record_id,file_path,file_name,sort_order)
                VALUES(local_row.record_id,merged->>'kta_path','KTA',1);
            END IF;
            UPDATE general_affair_cooperation_inputs SET kta_path=NULL WHERE id=link.input_id;
          END IF;
          UPDATE secretary_file_records SET file_code=merged->>'code',title=merged->>'title',
            document_date=(merged->>'date')::date,document_time=(merged->>'time')::time,
            status=merged->>'status',description=merged->>'notes',paid_by=(merged->>'paid_by')::integer,
            paid_at=(merged->>'paid_at')::timestamp,
            counterparty_name=(SELECT institution_name FROM general_affair_cooperations
              WHERE id=(merged->>'cooperation_id')::bigint),
            keywords='ga_cooperation_input,cooperation_id:'||(merged->>'cooperation_id'),
            updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
            WHERE id=local_row.record_id;
          UPDATE general_affair_cooperation_inputs SET code=merged->>'code',unit_code=merged->>'unit',
            cooperation_id=(merged->>'cooperation_id')::bigint,
            document_at=(merged->>'date')::date+coalesce((merged->>'time')::time,'00:00'::time),
            input_by_name=merged->>'title',notes=merged->>'notes',
            status=CASE WHEN merged->>'status'='draft' THEN 'pending' ELSE merged->>'status' END,
            updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id=link.input_id;
        END IF;
        UPDATE ems2_cooperation_input_source_links SET source_snapshot=incoming,conflict_fields='{{}}',
          source_deleted=false,synced_at=CURRENT_TIMESTAMP WHERE source_id=item.id;
      END LOOP;
      UPDATE ems2_cooperation_input_source_links l SET source_deleted=true
        WHERE NOT EXISTS(SELECT 1 FROM incoming_cooperation i WHERE i.id=l.source_id);
    END $sync$;
    SELECT 'linked='||count(*)||' conflicts='||count(*) FILTER(WHERE cardinality(conflict_fields)>0)
      ||' source_deleted='||count(*) FILTER(WHERE source_deleted)
      ||' initialized='||count(*) FILTER(WHERE source_snapshot IS NOT NULL)
      FROM ems2_cooperation_input_source_links;
    {end};"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-cooperation-inputs.php")], text=True))
    print(postgres(args.container, synchronization_sql(rows, args.apply)).strip())


if __name__ == "__main__":
    main()
