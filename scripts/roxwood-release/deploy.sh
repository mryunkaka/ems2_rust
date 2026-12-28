#!/usr/bin/env bash
# Installed separately so a checkout cannot change the deployment rules mid-run.
set -euo pipefail
umask 077
root=/mnt/project/ems2-public
live=/mnt/project/ems2-rust
remote=git@github.com:mryunkaka/ems2_rust.git
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin:/usr/bin:/bin"
export GIT_SSH_COMMAND='ssh -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=15'
cd "$root"
exec 9>"$live/storage/app/private/deployment-monitor/deploy.lock"
flock -n 9 || exit 0
repo="$root/main.git"
if [[ ! -d $repo ]]; then git init -q --bare "$repo"; fi
fetch_main() {
    git --git-dir="$repo" fetch -q --no-tags "$remote" refs/heads/main:refs/heads/main || return 1
    git --git-dir="$repo" rev-parse refs/heads/main
}
sha=$(fetch_main)
previous=$(readlink -f current)
[[ $previous == "$root/releases/"* && -x $previous/ems2-rust ]]
if [[ $previous == "$root/releases/$sha" ]]; then exit 0; fi
echo "Checking origin/main $sha"
tmp=$(mktemp -d "$root/stage.XXXXXXXX")
qa=
cleanup() {
    if [[ -n $qa ]]; then docker stop "$qa" >/dev/null || true; fi
    find "$tmp" -depth -delete
}
trap cleanup EXIT
git --git-dir="$repo" archive "$sha" | tar -x -C "$tmp"
rsync -ac --delete --exclude=/node_modules --exclude=/target "$tmp/" "$root/build/"
cd "$root/build"
npm ci --no-audit --no-fund
npm run types:check
node scripts/test-pharmacy-choice.mjs
node scripts/test-mdt-sites.cjs
node scripts/test-mdt-startup.cjs
APP_ENV=production APP_DEBUG=false npm run build
qa=$(docker run -d --rm -p 127.0.0.1::5432 -e POSTGRES_DB=release_test -e POSTGRES_PASSWORD="$(openssl rand -hex 24)" postgres:18-alpine)
(
    for i in {1..30}; do
        docker exec "$qa" pg_isready -h 127.0.0.1 -U postgres >/dev/null && break
        sleep 1
    done
    port=$(docker port "$qa" 5432/tcp | cut -d: -f2)
    [[ $port =~ ^[0-9]+$ ]]
    export DATABASE_URL="postgres://postgres:$(docker exec "$qa" printenv POSTGRES_PASSWORD)@127.0.0.1:$port/release_test"
    export APP_ENV=testing DB_CONNECTION=postgres TEST_DATABASE_URL="$DATABASE_URL"
    cargo test --locked --test pharmacy_summary --test medical_directory_units --test dashboard -- --test-threads=1
)
docker stop "$qa" >/dev/null
qa=
cargo build --locked --release
asset=$(node -p "require('./public/build/manifest.json')['resources/js/app.tsx'].file")
test -s "public/build/$asset"
candidate="$tmp/runtime"
mkdir "$candidate"
cp target/release/ems2-rust "$candidate/"
cp -r public resources "$candidate/"
ln -s "$live/storage" "$candidate/storage"
ln -s "$live/.env" "$candidate/.env"
# Retain the immediately previous client's lazy-loaded chunks.
rsync -a --ignore-existing "$previous/public/build/assets/" "$candidate/public/build/assets/"
[[ $(fetch_main) == "$sha" ]] || { echo "Superseded $sha"; exit 0; }
cd "$candidate"
APP_ENV=production APP_DEBUG=false EMS_HOSPITAL=roxwood ./ems2-rust migrate --force
cd "$root"
release="$root/releases/$sha"
if [[ -d $release ]]; then mv "$release" "$tmp/old-attempt"; fi
mv "$candidate" "$release"
switch_to() {
    ln -s "$1" "$tmp/link"
    mv -Tf "$tmp/link" "$root/current"
}
probe() {
    local port=$1
    for i in {1..35}; do
        if curl --max-time 4 -fs "http://127.0.0.1:$port/login" -o "$tmp/login" &&
            grep -Fq '"hospital":"roxwood"' "$tmp/login" && grep -Fq "$asset" "$tmp/login" &&
            curl --max-time 4 -fs "http://127.0.0.1:$port/build/$asset" -o /dev/null; then return 0; fi
        sleep 1
    done
    return 1
}
rollback() {
    trap - ERR
    echo "Restoring $previous" >&2
    switch_to "$previous"
    systemctl --user restart ems2-roxwood-standby
    systemctl --user restart ems2-rust ems2-rust-interview-worker
    exit 1
}
switch_to "$release"
trap rollback ERR
systemctl --user restart ems2-roxwood-standby
probe 18084
systemctl --user restart ems2-rust
probe 18082
probe 8082
systemctl --user restart ems2-rust-interview-worker
systemctl --user is-active --quiet ems2-rust-interview-worker
trap - ERR
echo "Published $sha"
