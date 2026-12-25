#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PLAYWRIGHT_CORE_PATH:?Set PLAYWRIGHT_CORE_PATH}"
: "${CHROMIUM_PATH:?Set CHROMIUM_PATH}"
port_http=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
log_dir=$(mktemp -d)
name=ems2-document-search-qa-$$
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
docker exec -i "$name" psql -U qa -d qa -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pgcrypto;
INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
VALUES ('Programmer Roxwood',crypt('1234',gen_salt('bf')),1,1,'Director','roxwood','general_practitioner','Executive','1998-04-28','qa/contract.png');
INSERT INTO document_folders(unit_code,division,name) VALUES ('roxwood','Medical Affair','QA Folder');
INSERT INTO document_files(unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status,
    uploaded_by_name_snapshot,file_size_bytes,file_ext,tags,created_at)
SELECT 'roxwood',id,'Medical Affair','Search navigation QA','qa.txt','documents/qa.txt',
'Unique appears earlier. '||repeat(E'Long paragraph for scrolling.\n',150)||'Unique search phrase'||repeat(E'\nFollowing text.',30),'done',
'QA Uploader',2048,'txt','QA tag','2026-12-21 09:30:00'
FROM document_folders WHERE name='QA Folder';
SQL
export QA_DOCUMENT_ID=$(docker exec "$name" psql -U qa -d qa -Atc "SELECT id FROM document_files WHERE title='Search navigation QA'")
export QA_BASE_URL="http://127.0.0.1:$port_http"
target/release/ems2-rust >"$log_dir/server.log" 2>&1 &
server=$!
for i in $(seq 1 60); do curl -fsS "$QA_BASE_URL/login" >/dev/null 2>&1 && break; sleep 1; done
node scripts/qa-document-search-browser.cjs
