#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH to playwright-core}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH to a Chromium executable}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
echo "QA logs: $log_dir"
name=ems2-historical-browser-qa-$$
cleanup() { if [ -n "${server:-}" ]; then kill "$server" 2>/dev/null || true; fi; docker stop "$name" >/dev/null 2>&1 || true; }
finish_qa() {
    local status=$?
    cleanup
    if [ "$status" -ne 0 ]; then
        for log in "$log_dir"/*.log; do
            [ -f "$log" ] || continue
            echo "QA: $(basename "$log")" >&2
            tail -n 20 "$log" >&2 || true
        done
    fi
    rm -rf -- "$log_dir"
    return "$status"
}
trap finish_qa EXIT
docker run --rm -d --name "$name" -e POSTGRES_PASSWORD=qa-isolated -e POSTGRES_USER=qa -e POSTGRES_DB=qa -p 127.0.0.1::5432 postgres:18-alpine >/dev/null
for i in $(seq 1 60); do docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1 && break; sleep 1; done
port=$(docker port "$name" 5432/tcp | sed 's/.*://')
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres APP_URL=http://127.0.0.1:$port_http SERVER_HOST=127.0.0.1 SERVER_PORT="$port_http" APP_ENV=testing APP_DEBUG=false
target/release/ems2-rust migrate --force >"$log_dir/migrate.log" 2>&1
docker exec -i "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Browser',crypt('1234',gen_salt('bf')),1,1,'Manager','roxwood','general_practitioner','1998-04-28','qa/contract.png') RETURNING id AS doctor_id \gset
INSERT INTO medical_records(patient_name,patient_citizen_id,patient_occupation,patient_dob,patient_gender,medical_result_html,visibility_scope,operasi_type,doctor_id,created_by)
VALUES ('Historical Browser','QABROWSER','Civilian','1990-01-01','Laki-laki','<p>QA</p>','standard','minor',:doctor_id,:doctor_id) RETURNING id AS record_id \gset
INSERT INTO medical_record_unlinked_assistants(medical_record_id,full_name,sort_order) VALUES (:record_id,'Source Assistant QA',1);
UPDATE user_rh SET division='Medical Affair' WHERE id=:doctor_id;
INSERT INTO specialist_assessment_source_snapshots
  (assessment_code,source_id,unit_code,request_id,user_name,from_position,to_position,assessor,
   clinical,training,readiness,total,recommendation,assessed_at)
SELECT 'SPA-QA-'||n,n,'roxwood',n,'QA Specialist '||n,'Co. Asst','Dokter Umum','QA Assessor',
       90,80,85,255,'recommended',TIMESTAMP '2026-12-01' + n * INTERVAL '1 day'
FROM generate_series(1,12) n;
INSERT INTO specialist_authorization_source_snapshots
  (authorization_code,source_id,unit_code,user_name,specialty,scope,effective,status,approver)
VALUES ('SAU-QA',1,'roxwood','QA Specialist 1','Bedah','Lingkup QA','2026-12-01','active','QA Approver');
INSERT INTO specialist_medic_snapshots(unit_code,source_row,full_name,position,status,export_cells)
SELECT 'roxwood', n, 'QA Medic '||n, position, status,
       jsonb_build_array(n::text,'QA Medic '||n,'-','-','-','-',label,'Tanpa Batch',status,'-','0','Lengkap','-')
FROM (VALUES (1,'paramedic','Paramedic','Available'), (2,'paramedic','Paramedic','Scheduled Leave'),
             (3,'co_asst','Co. Asst','On Leave'), (4,'specialist','Dokter Spesialis','Resigned')) v(n,position,label,status);
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Leave Manager',crypt('1234',gen_salt('bf')),1,1,'Manager','roxwood','general_practitioner','Human Resource','1998-04-28','qa/contract.png');
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,batch)
SELECT 'QA Leave '||lpad(n::text,2,'0'),crypt('1234',gen_salt('bf')),1,1,'Staff','roxwood','general_practitioner','Medis',77
FROM generate_series(1,30) n;
INSERT INTO cuti_requests(user_id,request_code,start_date,end_date,days_total,status,created_at)
SELECT id,'QA-LEAVE-'||id,'2099-01-01','2099-01-02',2,'pending',NOW()
FROM user_rh WHERE full_name LIKE 'QA Leave %' AND batch=77;
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS http://127.0.0.1:$port_http/login >/dev/null 2>&1 && break; sleep 1; done
export QA_RECORD_ID=$(docker exec "$name" psql -U qa -d qa -Atc "SELECT id FROM medical_records WHERE patient_citizen_id='QABROWSER'")
export QA_BASE_URL=http://127.0.0.1:$port_http QA_NAME='QA Browser' QA_PIN=1234
node scripts/qa-historical-medical-browser.cjs
docker exec "$name" psql -U qa -d qa -Atc "SELECT (patient_name='Historical Browser Updated') AND (SELECT count(*)=1 FROM medical_record_unlinked_assistants WHERE medical_record_id=$QA_RECORD_ID) FROM medical_records WHERE id=$QA_RECORD_ID" | grep -qx t
echo 'Database verification passed.'
