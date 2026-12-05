# Portable Laravel Rust deployment package

## Readiness

This is a deployment preparation guide, not a production approval. The target now includes login/session foundations with remember-device restoration, staff registration with private identity-document uploads, a read-only Medical Center monitor, a fixed-host upstream client, normalized records, a transactional snapshot importer, and the `medical-center:pull` command scheduled every five minutes. The HR leave-expiration command `hr:expire-leave` and identity temporary-file cleanup `identity:cleanup-temp` are scheduled daily at 17:00 UTC (00:00 Asia/Jakarta); pharmacy cleanup `farmasi:cleanup` runs daily at 17:10 UTC. Their console output contains aggregate counts only. Feature parity, application-wide authorization, remaining dashboards/jobs, host package compatibility, and cutover gates remain incomplete. Do not point production traffic at this application or run its migrations against production.

## Current host evidence

On 2026-12-04 UTC, a read-only `HEAD https://roxwoodhospitalime.my.id/` returned HTTP 302 to `/dashboard/rekap_farmasi.php`, with `Server: LiteSpeed` and `X-Powered-By: PHP/8.5.13`. This confirms that the production domain still serves the legacy PHP application; no Rust production cutover has occurred. Source deployment documentation records cPanel Git Version Control, Cron Jobs, and Terminal use, which verifies those specific cPanel capabilities only. The hosting package/account limits remain unverified: no evidence proves that it allows a persistent Rust binary, a custom startup executable, restart supervision, reverse-proxy/port binding, MySQL access from a Rust process, worker/cron execution under Rust, writable private storage, or TLS configuration. Node.js support alone cannot answer those questions.

Obtain the hosting package name or control-panel capability page and verify each item above before deciding whether this host can run the Rust service. Until then, mark shared-host deployment unsupported/unverified. Do not change DNS or deploy externally as part of this preparation.

## Portable build and runtime contract

The host must provide Linux for the selected target architecture and compatible glibc, or the release must be built against a compatible target image. Pin and record the target triple and libc baseline after the hosting environment is verified. The current scaffold reads `SERVER_HOST` and `SERVER_PORT` for binding on a conventional host. Bundle and install the Dioxus frontend assets from the repository root:

```sh
cargo run --locked --manifest-path tools/frontend-build/Cargo.toml
```

This runs the pinned Dioxus CLI's web bundle step and installs the generated entry page and assets under `public/dioxus`. Include that directory in the deployment package: the web server serves `/dioxus/` from it, and Laravel Rust uses `public/dioxus/index.html` for authenticated application routes. Do not deploy a stale frontend directory beside a newer Rust binary.

Build the Rust backend with:

```sh
cargo build --release --locked --target-dir target
```

The production service must execute the Rust binary directly. Do not run PHP/Composer, Node.js, or a separate SSR/reverse-proxy runtime. Dioxus emits the browser glue and WebAssembly assets at build time; the app serves those static assets. The app health route is `/up` in the current scaffold. Legacy `.php` URLs remain compatibility paths handled by Rust routes; they do not invoke PHP.

## Local release smoke check

The current release build succeeded with `cargo build --release --locked` on `x86_64` Linux with glibc 2.39. The resulting binary is a dynamically linked x86-64 ELF. The current local preview process listens at `127.0.0.1:8080`; `/up` and `/login` return HTTP 200, and `/dioxus/dioxus` returns HTTP 302 to `/login` locally and through the existing Cloudflare tunnel. The browser preview currently uses in-memory sessions and a placeholder MySQL URL, so it verifies the shell and routing only; authenticated actions are verified by the isolated synthetic MySQL test suite, not through that preview. The unknown production hosting package's architecture and libc remain unverified.

Required environment configuration includes `APP_ENV=production`, `APP_DEBUG=false`, a high-entropy application/session key, the production `APP_URL`, `SERVER_HOST=127.0.0.1`, a host-assigned `SERVER_PORT`, `DB_CONNECTION=mysql`, `DB_TIMEZONE=+07:00` (or the exact legacy database offset), a restricted MySQL `DATABASE_URL`, secure cookie/session settings, a private upload directory, and the chosen queue/cache/mail/integration settings. MySQL connections use this offset for the session, and pharmacy online-check transitions use it for legacy timestamp comparisons. If Web Push is enabled, supply `WEB_PUSH_SUBJECT`, `WEB_PUSH_PUBLIC_KEY`, and `WEB_PUSH_PRIVATE_KEY` through the host secret manager; otherwise push delivery is skipped. The app trusts forwarded scheme/host headers only from loopback proxies by default; configure the exact reverse-proxy addresses when the host uses a non-loopback proxy. This is required for HTTPS redirects and secure cookies behind TLS termination. Provide values through the hosting secret manager; never commit real values. The framework's default `local` disk stores registration documents under `storage/app/private`; mount that path on persistent, access-controlled storage, back it up with the database, and do not expose it as a static web directory. Current-user identity document preview/download is available through authenticated Rust routes; manager review and other module document flows remain pending.

For a Cloudflare Tunnel pointing at the local Rust server on port 8080, set the published application's service URL to `http://localhost:8080` (or the actual HTTP listener address). Do not set `https://localhost:8080` unless the Rust listener itself is configured with TLS; Cloudflare's public HTTPS edge does not require HTTPS between `cloudflared` and the local HTTP origin. The Rust process must also be running and listening on that port, otherwise Cloudflare reports a 502 host error. `/`, `/dioxus`, and `/dioxus/dioxus` redirect to the clean `/login` URL; Dioxus assets remain under `/dioxus/assets`. Registered Rust page routes serve the same Dioxus shell on refresh.

Use the hosting supervisor to start the binary, restart on failure, pass SIGTERM for graceful shutdown, and keep logs in a redacted destination. If required by the selected queue driver, run the Rust queue worker under a separate supervised process. Run the scheduler through the framework's Rust scheduler entry point or the host's cron invoking the Rust binary; do not schedule PHP scripts. Configure TLS at the verified host reverse proxy and preserve the `Host` and forwarded HTTPS headers.

The Medical Center integration uses `MEDICAL_CENTER_API_URL`, `MEDICAL_CENTER_API_KEY`, `MEDICAL_CENTER_API_TIMEOUT`, and `MEDICAL_CENTER_API_MAX_PAGES`. Keep the API key in the host secret manager. The command can be invoked directly as `ems2_rust medical-center:pull`; it prints aggregate counts only. The app scheduler runs it every five minutes with a two-hour overlap lock. It also runs `hr:expire-leave` and `identity:cleanup-temp` daily at 17:00 UTC, and `farmasi:cleanup` daily at 17:10 UTC, with two-hour overlap locks. The pharmacy cleanup uses a shared atomic cache lock for scheduler and manual runs. Set `EMS2_IDENTITY_TEMP_DIR` to the private directory containing legacy temporary identity images when it differs from `storage/identity`; the command only removes matching regular files older than 24 hours and never scans subdirectories. Run the scheduler continuously with `ems2_rust schedule:work`, or use a host cron that invokes `ems2_rust schedule:run` every minute. Invoke data-changing commands manually only for deliberate maintenance after their feature and data-protection gates are approved.

## Schema migration, backup, and rollback gate

Laravel for Rust migrations are forward-only. Before deployment, create a fresh production backup using the provider's supported consistent MySQL backup method, verify its size and checksum, restore it into an isolated staging instance of the same engine/version, and run the schema and per-table row/checksum comparison. Keep the backup encrypted with access restricted to designated operators. Record retention and deletion.

Before applying any additive migration, record its exact DDL, lock/downtime implications, expected duration, compatibility window, and verification query. Snapshot the pre-migration baseline. Do not assume a database rollback command exists. The rollback plan is to stop traffic, restore the verified pre-cutover backup into a clean replacement database, point the prior application at that restored database, verify health and checksums, and resume traffic. Practice this on staging first.

The staging restore performed for this audit verifies that the supplied dump can be read in an isolated MySQL 8.0.46 instance. A separate clone was upgraded with all 7 target migrations; exact row counts and SHA-256 checksums over all original columns matched across all 131 baseline tables. The migrations add framework and feature tables but do not recreate the EMS2 legacy schema on a bare database: restore the current EMS2 backup before starting the full application. See [`EMS2_BASELINE_UPGRADE_AUDIT.md`](../migration/EMS2_BASELINE_UPGRADE_AUDIT.md). The supplied dump and test clone are not production backups and do not satisfy the production backup/restore gate.

## Cutover checklist (not yet approved)

1. Close every parity/security gate in `EMS2_AUDIT.md` and run browser/end-to-end tests using synthetic accounts and records.
2. Verify this host can run and supervise the Rust binary, connect only to the intended MySQL database, run workers/cron, serve assets, and provide TLS.
3. Take and restore-test a fresh backup. Freeze writes only under an approved maintenance window and publish a tested restore plan.
4. Apply only reviewed forward migrations, verify schema and row/checksum baselines, start Rust, and check `/up`, login, role guards, uploads, and critical reports.
5. Switch traffic only after the above checks pass. Keep a named operator and the exact rollback commands available; do not use DNS changes as an untested rollback mechanism.

## Same-domain alternative

If shared hosting cannot supervise Rust, retain `https://roxwoodhospitalime.my.id/` as the public domain and place a Rust-capable managed VM/container service behind a reverse proxy that owns the existing origin. This requires an operator-approved provider, networking/TLS plan, database connectivity, and a controlled origin change. No provider, DNS change, or external deployment is selected or performed here.
