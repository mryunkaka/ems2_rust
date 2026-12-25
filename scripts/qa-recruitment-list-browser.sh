#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH to playwright-core}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH to a Chromium executable}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-recruitment-browser-qa-$$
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
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Candidate Manager',crypt('1234',gen_salt('bf')),1,1,'Manager','roxwood','general_practitioner','Human Resource','1998-04-28','qa/contract.png') RETURNING id AS manager_id \gset
INSERT INTO recruitment_portal_settings(id,track,is_open,current_batch) VALUES (2,'assistant_manager',1,6)
ON CONFLICT(track) DO UPDATE SET current_batch=6;
INSERT INTO medical_applicants(ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,ga_batch)
VALUES ('QA Medical Candidate','QAMEDICAL',25,'123','ya','ya','medical_candidate','interview',1) RETURNING id AS medical_id \gset
INSERT INTO ai_test_results(applicant_id,answers_json,duration_seconds,score_total,decision)
VALUES (:medical_id,'{}',120,70,'recommended');
INSERT INTO applicant_interview_results(applicant_id,total_hr,average_score,final_grade,ml_confidence,is_locked)
VALUES (:medical_id,1,80,'baik',90,0);
INSERT INTO interview_criteria(code,label,weight,is_active,recruitment_type) VALUES ('qa_browser','QA',1,1,'medical_candidate') RETURNING id AS criterion_id \gset
INSERT INTO applicant_interview_scores(applicant_id,hr_id,criteria_id,score) VALUES (:medical_id,:manager_id,:criterion_id,4);
INSERT INTO medical_applicants(ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,ga_batch)
VALUES ('QA Assistant Old','QAASSIST',25,'123','ya','ya','assistant_manager','submitted',3);
INSERT INTO medical_applicants(ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,ga_batch)
VALUES ('QA Assistant Latest','QAASSIST',25,'123','ya','ya','assistant_manager','final_review',4)
RETURNING id AS assistant_id \gset
INSERT INTO ai_test_results(applicant_id,answers_json,duration_seconds,score_total,decision)
VALUES (:assistant_id,'{}',120,70,'recommended');
INSERT INTO applicant_interview_results(applicant_id,total_hr,average_score,final_grade,ml_confidence,is_locked)
VALUES (:assistant_id,1,80,'baik',90,1);
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS http://127.0.0.1:$port_http/login >/dev/null 2>&1 && break; sleep 1; done
export QA_BASE_URL=http://127.0.0.1:$port_http QA_NAME='QA Candidate Manager' QA_PIN=1234
export QA_DECISION_ID="$(docker exec "$name" psql -U qa -d qa -Atc "SELECT id FROM medical_applicants WHERE ic_name='QA Assistant Latest'")"
export QA_PREVIEW_ID="$(docker exec "$name" psql -U qa -d qa -Atc "SELECT id FROM medical_applicants WHERE ic_name='QA Medical Candidate'")"
node scripts/qa-recruitment-list-browser.cjs
