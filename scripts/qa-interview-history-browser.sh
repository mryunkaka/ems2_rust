#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH to playwright-core}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH to Chromium}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-interview-history-browser-qa-$$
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
echo "QA logs: $log_dir"
docker run --rm -d --name "$name" -e POSTGRES_PASSWORD=qa-isolated -e POSTGRES_USER=qa -e POSTGRES_DB=qa -p 127.0.0.1::5432 postgres:18-alpine >/dev/null
for i in $(seq 1 60); do docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1 && break; sleep 1; done
port=$(docker port "$name" 5432/tcp | sed 's/.*://')
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres APP_URL=http://127.0.0.1:$port_http SERVER_HOST=127.0.0.1 SERVER_PORT="$port_http" APP_ENV=testing APP_DEBUG=false EMS_OCR_KEYS_ENCRYPTION_KEY=
target/release/ems2-rust migrate --force >"$log_dir/migrate.log" 2>&1
docker exec -i "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA History Manager',crypt('1234',gen_salt('bf')),1,1,'Manager','roxwood','general_practitioner','1998-04-28','qa/contract.png');
INSERT INTO medical_applicants(ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,ga_batch)
VALUES ('QA History Candidate','QAHISTORY',25,'123','ya','ya','medical_candidate','accepted',1);
INSERT INTO ems2_interview_history_snapshots(applicant_id,reviewer_id,applicant_fingerprint,reviewer_fingerprint,source_data)
SELECT a.id,u.id,
md5(concat_ws(chr(31),coalesce(a.ic_name::text,''),coalesce(a.citizen_id::text,''),coalesce(a.recruitment_type::text,''),
coalesce(a.target_role::text,''),coalesce(a.ga_batch::text,''),coalesce(a.motivation::text,''),coalesce(a.work_principle::text,''),coalesce(a.ic_phone::text,''))),
md5(concat_ws(chr(31),coalesce(u.full_name::text,''),coalesce(u.citizen_id::text,''),coalesce(u.unit_code::text,''))),
'{"questions":[{"question_key":"qa","question_text":"Pertanyaan sintetis","question_category":"Kategori QA","criterion_code":"QA","good_answer_guide":"Panduan baik QA","bad_answer_guide":"Panduan kurang baik QA","score":4}],"scores":[{"criterion_code":"QA","score":80,"notes":"Catatan sintetis"}]}'::jsonb
FROM medical_applicants a CROSS JOIN user_rh u WHERE a.ic_name='QA History Candidate' AND u.full_name='QA History Manager';
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS http://127.0.0.1:$port_http/login >/dev/null 2>&1 && break; sleep 1; done
export QA_BASE_URL=http://127.0.0.1:$port_http
export QA_CANDIDATE_ID="$(docker exec "$name" psql -U qa -d qa -Atc "SELECT id FROM medical_applicants WHERE ic_name='QA History Candidate'")"
node scripts/qa-interview-history-browser.cjs
