#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH to playwright-core}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH to a Chromium executable}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-live-chat-browser-qa-$$
cleanup() {
    if [ -n "${server:-}" ]; then kill "$server" 2>/dev/null || true; fi
    docker stop "$name" >/dev/null 2>&1 || true
}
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
docker run --rm -d --name "$name" --tmpfs /var/lib/postgresql:rw,size=1g \
    -e POSTGRES_PASSWORD=qa-isolated -e POSTGRES_USER=qa -e POSTGRES_DB=qa \
    -p 127.0.0.1::5432 postgres:18-alpine >/dev/null
for i in $(seq 1 60); do
    docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1 && break
    sleep 1
done
port=$(docker port "$name" 5432/tcp | sed 's/.*://')
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres
export QA_BASE_URL="http://127.0.0.1:$port_http" APP_URL="http://127.0.0.1:$port_http"
export SERVER_HOST=127.0.0.1 SERVER_PORT="$port_http" APP_ENV=testing APP_DEBUG=false
if [[ "${QA_LIVE_OCR_PROBE:-0}" != 1 || "${QA_BROWSER_TEST:-}" != scripts/qa-ocr-preflight.cjs ]]; then
    export EMS_OCR_KEYS_ENCRYPTION_KEY= EMS_OCR_API_KEY=
    export QA_EXPECT_OCR_UNAVAILABLE=1
fi
target/release/ems2-rust migrate --force >"$log_dir/migrate.log" 2>&1
docker exec -i "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Chat Staff',crypt('1234',gen_salt('bf')),1,1,'Staff','roxwood','general_practitioner','1998-04-28','qa/contract.png');
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('QA Music Director',crypt('1234',gen_salt('bf')),1,1,'Director','roxwood','general_practitioner','1998-04-28','qa/contract.png');
SQL
if [[ "${QA_BROWSER_TEST:-}" == scripts/qa-roxy-widget.cjs ]]; then
    docker exec "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 -c "INSERT INTO system_ai_settings(provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-only')" >/dev/null
fi
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do
    curl -fsS "$QA_BASE_URL/login" >/dev/null 2>&1 && break
    sleep 1
done
QA_FIXTURE_CONTAINER="$name" node "${QA_BROWSER_TEST:-scripts/qa-live-chat-browser.cjs}"
