"""Restore corroborated Roxwood relationships from the isolated December 25 cPanel restore."""
import subprocess, json, sys
def read(sql):
    return [line.split('\t') for line in subprocess.check_output(['sudo','mysql','-BN','ems2_check_251405','-e',sql],text=True).splitlines()]
rows=read("""select r.record_code,r.created_by,r.assistant_id,a.assistant_user_id,a.sort_order
from medical_records r left join medical_record_assistants a on r.id=a.medical_record_id
where r.source_provider='medical_center' and r.source_hospital='roxwood'""")
assert len(set(row[0] for row in rows))==242
payload=json.dumps([[r[0]]+[int(x) if x!='NULL' else None for x in r[1:]] for r in rows]).encode().hex()
sql="""BEGIN;
SET LOCAL search_path=public;
SET LOCAL lock_timeout='3s';
CREATE TEMP TABLE incoming ON COMMIT DROP AS
SELECT x->>0 code,(x->>1)::integer creator,(x->>2)::integer first_id,(x->>3)::integer aid,(x->>4)::integer ord
FROM jsonb_array_elements(convert_from(decode('PAYLOAD','hex'),'UTF8')::jsonb) x;
LOCK TABLE medical_records,medical_record_assistants IN SHARE ROW EXCLUSIVE MODE;
UPDATE medical_records r SET created_by=u.id FROM incoming i JOIN user_rh u ON u.id=i.creator
 WHERE r.record_code=i.code AND r.created_by IS NULL AND r.source_hospital='roxwood'
 AND u.unit_code='roxwood' AND length(u.citizen_id)>=6 AND strpos(r.remote_team_json::text,u.citizen_id)>0;
CREATE TEMP TABLE verified ON COMMIT DROP AS
SELECT DISTINCT r.id rid,u.id aid,i.ord,i.first_id,a.source_created_at
FROM incoming i JOIN medical_records r ON r.record_code=i.code AND r.source_hospital='roxwood'
JOIN user_rh u ON u.id=i.aid AND u.unit_code='roxwood'
JOIN ems2_dump_assistant_archive a ON a.medical_record_id=r.id AND a.source_user_id=u.id
 AND a.citizen_id=u.citizen_id AND a.unit_code='roxwood'
WHERE r.doctor_id IS DISTINCT FROM u.id AND length(u.citizen_id)>=6
 AND strpos(r.remote_assistants_json::text,'('||u.citizen_id||')')>0;
INSERT INTO medical_record_assistants(medical_record_id,assistant_user_id,sort_order,created_at,ems2_verified)
SELECT rid,aid,ord,source_created_at,true FROM verified v WHERE NOT EXISTS
 (SELECT FROM medical_record_assistants a WHERE a.medical_record_id=v.rid AND a.assistant_user_id=v.aid);
UPDATE medical_records r SET assistant_id=v.aid FROM verified v
 WHERE r.id=v.rid AND v.aid=v.first_id AND r.assistant_id IS NULL;
UPDATE ems2_work_session_snapshots e SET duration_seconds=s.duration_seconds,session_end=s.session_end
 FROM user_farmasi_sessions s WHERE e.local_user_id=s.user_id AND e.session_start=s.session_start
 AND e.unit_code='roxwood' AND s.duration_seconds=3405 AND s.session_end='2026-10-23 13:50:03'
 AND e.duration_seconds=1938111 AND e.session_end='2026-11-14 23:15:09';
DO $$ BEGIN
 IF EXISTS(SELECT FROM medical_record_assistants GROUP BY medical_record_id,assistant_user_id HAVING count(*)>1)
 OR EXISTS(SELECT FROM incoming i JOIN medical_records r ON r.record_code=i.code
 WHERE i.aid IS NOT NULL AND i.aid IS DISTINCT FROM r.doctor_id AND NOT EXISTS(
 SELECT FROM medical_record_assistants a WHERE a.medical_record_id=r.id AND a.assistant_user_id=i.aid))
 THEN RAISE EXCEPTION 'assistant mismatch'; END IF;
END $$;
""".replace('PAYLOAD',payload)
subprocess.run(['docker','exec','-i','ems2-rust-postgres','sh','-c','psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'],input=sql+('COMMIT;' if sys.argv[1:]==['--apply'] else 'ROLLBACK;'),text=True,check=True)
