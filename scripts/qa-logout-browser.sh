#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH}" "${CHROMIUM_PATH:?Set CHROMIUM_PATH}"
name=ems2-logout-qa-$$
server=""
log_dir=$(mktemp -d)
pgdata=$(mktemp -d "${TMPDIR:-/tmp}/ems-logout-pg.XXXXXX")
chmod 777 "$pgdata"
cleanup() { if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi; docker exec "$name" chmod -R a+rwX /var/lib/postgresql >/dev/null 2>&1 || true; docker rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$pgdata" 2>/dev/null || sudo -n rm -rf "$pgdata"; rm -rf -- "$log_dir"; }
trap cleanup EXIT
docker run --rm -d --name "$name" -e POSTGRES_USER=qa -e POSTGRES_PASSWORD=qa-isolated -e POSTGRES_DB=qa -v "$pgdata:/var/lib/postgresql" -p 127.0.0.1::5432 postgres:18-alpine >/dev/null
for i in $(seq 1 60); do docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1 && break; sleep 1; done
port=$(docker port "$name" 5432/tcp | sed 's/.*://')
http_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres APP_URL="http://127.0.0.1:$http_port" SERVER_HOST=127.0.0.1 SERVER_PORT="$http_port" APP_ENV=testing APP_DEBUG=false
target/release/ems2-rust migrate --force >"$log_dir/migrate.log" 2>&1
docker exec -i "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('Logout Browser QA',crypt('1234',gen_salt('bf')),1,1,'Director','roxwood','general_practitioner','Executive','1998-04-28','qa/contract.png');
SQL
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS "$APP_URL/login" >/dev/null 2>&1 && break; sleep 1; done
export QA_BASE_URL="$APP_URL"
node scripts/qa-logout-browser.cjs
