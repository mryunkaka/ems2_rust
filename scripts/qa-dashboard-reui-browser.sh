#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-dashboard-ui-qa-$$
finish_qa() {
    local status=$?
    if [ -n "${server:-}" ]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    docker stop "$name" >/dev/null 2>&1 || true
    if [ "$status" -ne 0 ]; then
        for log in "$log_dir"/*.log; do [ ! -f "$log" ] || tail -n 15 "$log" >&2; done
    fi
    PYTHONDONTWRITEBYTECODE=1 python3 -c 'import shutil,sys; shutil.rmtree(sys.argv[1])' "$log_dir"
    return "$status"
}
trap finish_qa EXIT
docker run --rm -d --name "$name" --tmpfs /var/lib/postgresql:rw,size=1g -e POSTGRES_PASSWORD=qa-isolated -e POSTGRES_USER=qa -e POSTGRES_DB=qa -p 127.0.0.1::5432 postgres:18-alpine >/dev/null
for i in $(seq 1 60); do docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1 && break; sleep 1; done
port=$(docker port "$name" 5432/tcp | sed 's/.*://')
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres APP_URL=http://127.0.0.1:$port_http SERVER_HOST=127.0.0.1 SERVER_PORT="$port_http" APP_ENV=testing APP_DEBUG=false PYTHONDONTWRITEBYTECODE=1
target/release/ems2-rust migrate --force >"$log_dir/migrate.log" 2>&1
docker exec -i "$name" psql -q -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Center Staff',crypt('1234',gen_salt('bf')),1,1,'Staff','roxwood','general_practitioner','Medical Affair','1998-04-28','qa/contract.png');
INSERT INTO medical_record_api_sync_runs(provider,hospital_code,status,pages_fetched,started_at,finished_at)
VALUES ('medical_center','roxwood','needs_review',3,'2026-12-01','2026-12-01');
INSERT INTO medical_records(source_provider,source_hospital,remote_record_id,patient_name,visibility_scope,medical_result_html,operasi_type)
VALUES ('medical_center','roxwood','qa-center','QA Patient','standard','QA','minor');
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS "http://127.0.0.1:$port_http/login" >/dev/null 2>&1 && break; sleep 1; done
export QA_BASE_URL="http://127.0.0.1:$port_http"
node scripts/qa-dashboard-reui-browser.cjs
