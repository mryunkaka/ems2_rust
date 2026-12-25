#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH to playwright-core}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH to Chromium}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-pharmacy-presence-qa-$$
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
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Presence User',crypt('1234',gen_salt('bf')),1,1,'Manager','roxwood','general_practitioner','1998-04-28','qa/contract.png');
UPDATE user_rh SET can_view_all_units=1 WHERE full_name='QA Presence User';
INSERT INTO user_farmasi_status(user_id,status,last_activity_at,last_confirm_at,auto_offline_at)
SELECT id,'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
       (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 hour' FROM user_rh WHERE full_name='QA Presence User';
INSERT INTO user_farmasi_sessions(user_id,medic_name,session_start)
SELECT id,full_name,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE full_name='QA Presence User';
INSERT INTO consumer_profiles (citizen_id,name) VALUES ('FORMATQA9','QA Formatted'),('ALPHAQA','QA Letters');
INSERT INTO ems2_pharmacy_audit_sales
(source_id,tx_hash,unit_code,source_medic_id,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
SELECT 940000+n,'qa-unit-'||n,'alta',999981,id,'QA Duty Medic','QA Consumer '||n,'QA Bundle',100,
       TIMESTAMP '2026-02-06 10:00:00'+n*INTERVAL '1 second'
FROM user_rh CROSS JOIN generate_series(1,2) AS n WHERE full_name='QA Presence User';
INSERT INTO salary (medic_user_id,medic_name,unit_code,period_start,period_end,bonus_40,status)
SELECT id,'QA Duty Medic','alta','2026-02-02','2026-02-06',100,'pending'
FROM user_rh WHERE full_name='QA Presence User';
WITH bundle AS (
    INSERT INTO packages (name,bandage_qty,ifaks_qty,painkiller_qty,price,unit_code)
    VALUES ('PAKET A QA',15,5,5,2000,'roxwood') RETURNING id
)
INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,
                   price,original_price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
SELECT 'FORMAT- QA.9',u.full_name,u.id,'Paramedic','roxwood',bundle.id,'PAKET A QA',
       2000,2000,15,5,5,md5(random()::text)||md5(clock_timestamp()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
FROM user_rh u CROSS JOIN bundle WHERE u.full_name='QA Presence User';
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS http://127.0.0.1:$port_http/login >/dev/null 2>&1 && break; sleep 1; done
export QA_BASE_URL=http://127.0.0.1:$port_http QA_PG_CONTAINER="$name"
node scripts/qa-pharmacy-presence-browser.cjs
