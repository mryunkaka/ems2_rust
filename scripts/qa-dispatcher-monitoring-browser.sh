#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-dispatcher-monitor-qa-$$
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
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres APP_URL=http://127.0.0.1:$port_http SERVER_HOST=127.0.0.1 SERVER_PORT="$port_http" APP_ENV=testing APP_DEBUG=false
target/release/ems2-rust migrate --force >"$log_dir/migrate.log" 2>&1
docker exec -i "$name" psql -q -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Monitoring User',crypt('1234',gen_salt('bf')),1,1,'Manager','roxwood','general_practitioner','Medis','1998-04-28','qa/contract.png');
WITH assignment AS (
 INSERT INTO dispatcher_assignments(assignment_code,status_code,unit_code,started_at,cleared_at,status,created_by,coordinate,location_name,note)
 SELECT 'QA-DSP','respon_lapangan','roxwood', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '1 hour',
 CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','cleared',id,'123,456','IGD','Catatan QA' FROM user_rh RETURNING id
) INSERT INTO dispatcher_assignment_members(assignment_id,medic_user_id)
 SELECT assignment.id,user_rh.id FROM assignment CROSS JOIN user_rh;
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS http://127.0.0.1:$port_http/login >/dev/null 2>&1 && break; sleep 1; done
export QA_BASE_URL=http://127.0.0.1:$port_http
node scripts/qa-dispatcher-monitoring-browser.cjs
