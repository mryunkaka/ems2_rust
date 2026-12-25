#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${EMS2_SOURCE_ROOT:?Set EMS2_SOURCE_ROOT}"
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH}"
directory=$(mktemp -d)
name=ems2-role-qa-$$
server=""
cleanup() {
    if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    docker rm -f "$name" >/dev/null 2>&1 || true
    rm -rf -- "$directory"
}
trap cleanup EXIT
python3 scripts/qa-ems2-role-fixtures.py --source-root "$EMS2_SOURCE_ROOT" --output "$directory/fixtures.json" --sql "$directory/fixtures.sql"
docker run --rm -d --name "$name" --tmpfs /var/lib/postgresql:rw,size=1g -e POSTGRES_USER=qa -e POSTGRES_PASSWORD=qa-isolated -e POSTGRES_DB=qa -p 127.0.0.1::5432 postgres:18-alpine >/dev/null
ready=0
for i in $(seq 1 60); do
    if docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1; then ready=1; break; fi
    sleep 1
done
if [[ "$ready" != 1 ]]; then docker logs "$name" >&2; exit 1; fi
port=$(docker port "$name" 5432/tcp | sed 's/.*://')
http_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
export DATABASE_URL="postgres://qa:qa-isolated@127.0.0.1:$port/qa" DB_CONNECTION=postgres APP_URL="http://127.0.0.1:$http_port" SERVER_HOST=127.0.0.1 SERVER_PORT="$http_port" APP_ENV=testing APP_DEBUG=false
target/release/ems2-rust migrate --force >"$directory/migrate.log" 2>&1
docker exec -i "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 <"$directory/fixtures.sql" >/dev/null
target/release/ems2-rust >"$directory/server.log" 2>&1 &
server=$!
ready=0
for i in $(seq 1 60); do
    if curl -fsS "$APP_URL/login" >/dev/null 2>&1; then ready=1; break; fi
    if ! kill -0 "$server" 2>/dev/null; then tail -20 "$directory/server.log" >&2; exit 1; fi
    sleep 1
done
if [[ "$ready" != 1 ]]; then echo 'QA server tidak siap' >&2; exit 1; fi
export QA_BASE_URL="$APP_URL" QA_ROLE_FIXTURES="$directory/fixtures.json"
echo "QA logs: $directory"
TMPDIR=/tmp node scripts/qa-ems2-role-navigation.cjs
