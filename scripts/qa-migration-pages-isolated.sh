#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${QA_NAME:?Set QA_NAME}"
: "${QA_PIN:?Set QA_PIN}"
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH}"
source_container="${QA_SOURCE_CONTAINER:-ems2-rust-postgres}"
name="ems2-page-qa-$$"
server=""
cleanup() {
    if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    docker rm -f "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT
image=$(docker inspect --format '{{.Config.Image}}' "$source_container")
docker run --rm -d --name "$name" -e POSTGRES_USER=qa -e POSTGRES_PASSWORD=isolated-qa -e POSTGRES_DB=qa -p 127.0.0.1::5432 "$image" >/dev/null
ready=0
for i in $(seq 1 60); do
    if docker exec "$name" pg_isready -h 127.0.0.1 -U qa -d qa >/dev/null 2>&1; then ready=1; break; fi
    if [[ "$(docker inspect --format '{{.State.Running}}' "$name" 2>/dev/null || true)" != true ]]; then
        echo "QA PostgreSQL berhenti sebelum siap." >&2
        docker logs "$name" >&2 || true
        exit 1
    fi
    sleep 1
done
if [[ "$ready" != 1 ]]; then echo 'QA PostgreSQL tidak siap' >&2; exit 1; fi
docker exec "$source_container" sh -c 'pg_dump --no-owner --no-acl -U "$POSTGRES_USER" -d "$POSTGRES_DB"' |
    docker exec -i "$name" psql -v ON_ERROR_STOP=1 -U qa -d qa >/dev/null
# Clear sessions only in the disposable database so live sessions remain valid.
docker exec "$name" psql -v ON_ERROR_STOP=1 -U qa -d qa -c 'TRUNCATE login_devices, sessions' >/dev/null
db_port=$(docker port "$name" 5432/tcp | sed 's/.*://')
http_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
export DATABASE_URL="postgres://qa:isolated-qa@127.0.0.1:$db_port/qa" DB_CONNECTION=postgres
export APP_URL="http://127.0.0.1:$http_port" SERVER_HOST=127.0.0.1 SERVER_PORT="$http_port"
export QA_BASE_URL="$APP_URL"
target/release/ems2-rust >"${QA_SERVER_LOG:-/tmp/ems2-page-qa-server.log}" 2>&1 &
server=$!
for i in $(seq 1 60); do
    if curl -fsS "$APP_URL/login" >/dev/null 2>&1; then break; fi
    if ! kill -0 "$server" 2>/dev/null; then echo 'QA server stopped'; exit 1; fi
    sleep 1
done
node "${QA_BROWSER_SCRIPT:-scripts/qa-live-migration-pages.cjs}"
