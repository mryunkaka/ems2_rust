# EMS2 migration audit

## Scope and current state

Source: `/mnt/data/projects/workspace/ems2`

Target: this repository, Laravel for Rust `0.2.0` (Cargo.lock pins resolved dependencies).
Source entrypoint inventory: 356 PHP files in the application tree, excluding vendor, node_modules, storage, logs, and upload data. The source uses PHP file-based entrypoints rather than a Laravel `routes/` and `app/` tree. Target has partial implementations for authentication/session basics, the Programmer Roxwood invariant, the Medical Center monitor and pull flow, and selected framework support. Most of the 356 inventoried source files remain pending or partial; the target is not feature-complete or production-ready.

## Feature inventory and parity status

The complete filename-level inventory is in [`EMS2_FEATURE_MATRIX.tsv`](EMS2_FEATURE_MATRIX.tsv). It contains all 356 PHP source files and explicit columns for HTTP action, authorization, database objects, business flow, screen, inputs/outputs, sensitivity, Rust implementation, and parity tests. Unverified columns are marked pending; filenames are discovery evidence, not a claim that behavior has been audited.

| Source area | PHP files | Sensitive coverage | Target status |
| --- | ---: | --- | --- |
| `dashboard/` | 162 | Medical records, HR, recruitment, pharmacy, reports, and administration; per-page guards and sidebar visibility require review | Pending feature-by-feature audit and implementation |
| `actions/` | 50 | Writes and business transitions; map each action to callers, permissions, and transaction boundaries | Pending |
| `config/` | 36 | Roles, permissions, integrations, and credentials; inspect without copying secrets | Pending |
| `assets/` | 24 | UI assets; identify runtime dependencies and avoid copying local/private media | Pending |
| `ajax/` | 19 | Request/response contracts and authorization; enumerate endpoints | Pending |
| `public/` | 13 | Public entrypoints and static files; classify uploads and access controls | Pending |
| `tests/` | 12 | Existing behavioral evidence; inspect fixtures for PHI before reuse | Pending |
| `cron/` | 10 | Scheduled business tasks and integrations | Pending |
| `auth/` | 9 | Login/session/password behavior and hash compatibility | Pending |
| `bin/` | 5 | CLI, maintenance, and operational tasks | Pending |
| `helpers/` | 4 | Shared business and security behavior | Pending |
| `partials/` | 4 | Shared screens and navigation/sidebar visibility | Pending |
| `api/` | 3 | API routes, middleware, request/response parity | Pending |
| repository-root PHP | 3 | Direct entrypoints and deployment helpers | Pending |
| `migrations/` | 2 | Legacy schema changes; compare against restored baseline before porting | Pending |

The source also contains requirements and operational docs under `docs/`, including medical records, recruitment, integrations, AI queues, and shared-hosting deployment. These and each row in the matrix still need behavior-level review. Counts are based on `.php` source files only; this is not a feature-complete matrix.

## Authorization invariant

The source `AGENTS.md` requires Programmer Roxwood to have full dashboard access regardless of division. The identity predicate is `ems_current_user_is_programmer_roxwood()` and handles an optional `dr.` prefix. The target now has a normalized Rust identity predicate with unit tests. See [`EMS2_AUTHORIZATION_BASELINE.md`](EMS2_AUTHORIZATION_BASELINE.md) for the source-level role/division/position/unit rules. Server-side route/action guards and sidebar visibility tests are not implemented yet; the predicate alone does not satisfy the invariant.

## Authentication audit

The login contract reads `user_rh`, normalizes the submitted name, verifies that exactly one matching account passes PHP `password_verify`, and applies a 5-failure/15-minute rate limit by IP and name/IP. It then checks verification and the administrator-controlled `is_active` flag, records leave information, handles active `remember_tokens`/other-device confirmation, writes `user_rh` session state, and enforces profile prerequisites on protected pages. The source access helper explicitly treats `is_active` as authoritative; resignation fields are historical and must not override reactivation. Registration accepts identity/contact fields and unit-specific identity-document uploads. Logout revokes remember-login state and destroys the session. Shared guards cover CSRF, session/remember cookies, trainee position restrictions, and request throttling. See the nine `auth/` rows in the feature matrix for pending details.

The Rust target now has an `user_rh` provider, Dioxus login and staff-registration forms, compatibility POST URLs, normalized-name bcrypt matching, 5/15-minute IP and name/IP rate limits, active-account checks, a 365-day PHP-format remember cookie backed by bcrypt-hashed `remember_tokens`, explicit other-device confirmation/force-login, cookie-based session restoration, position-based default redirects, safe intended-event redirects, JSON `/auth/check_session.php` compatibility, authenticated dashboard placeholder, active cuti information, profile prerequisite gates, and session logout/token revocation using both POST and legacy GET with unit-aware redirects. Pending confirmation stores only the user ID in the session, not the submitted PIN. Dashboard props now project normalized position/division (including the legacy trainee-to-Medis fallback), unit, and cross-unit capability. Registration covers identity/contact data, fixed Staff role, batch-derived staff code, Roxwood KTP/SKB requirements, image validation/compression, private-disk upload, other-document metadata, duplicate checks, and pending account state; synthetic MySQL HTTP tests cover these paths plus Alta registration without documents. Auth tests cover successful login/logout, a wrong PIN, legacy token restoration, lockout, active-device force-login, intended-event capture and redirect, current cuti-period display, a specialist profile prerequisite, normalized dashboard projection, and valid, expired, malformed, and session-backed check-session states.

The Dioxus `/account/documents` page and `GET /api/ui/profile-documents` list the current user's uploaded identity and qualification documents without returning private storage paths. Preview and download requests go through authenticated `GET /actions/profile-documents`; each request resolves paths from the signed-in user's own `user_rh` row, serves only validated `storage/user_docs/` PNG/JPEG paths from the private Laravel `local` disk, and sends no-store and restrictive content-security headers. Additional document metadata supports both JSON arrays and the legacy single-path format. The same page now provides the source-compatible change-PIN flow at `POST /account/pin`: current PIN must verify, new PIN and confirmation must match, all values must be four ASCII digits, and the new hash is stored with Laravel Rust's bcrypt helper. It does not log or return PIN material. Synthetic MySQL and fake-disk tests cover guest redirects, owner-only listing, additional-document preview, inline/download responses, private headers, missing/unknown document fields, PIN format, wrong-current-PIN no-write behavior, successful replacement with a leading-zero PIN, and unauthenticated rejection. General profile-field editing, document deletion/replacement, manager access to other employees' files, and the shared document library remain pending. Do not treat authentication or profile parity as complete; corresponding feature-matrix rows remain partial.

The migrated cuti-expiration job `hr:expire-leave` is scheduled daily at 17:00 UTC (00:00 Asia/Jakarta) with an overlap lock. It resets fields only when the cuti end date is before the current Jakarta date and records the event in the existing `account_update_logs` table. Its CLI output contains counts only. This follows the login/dashboard helper's inclusive end-date rule; the PHP cron's current-time comparison can expire a leave on its end date after midnight. The PHP cron's `account_logs` insert references action/details columns absent from the dump schema; the Rust job uses the available HR audit table without changing the legacy schema.

The Rust `identity:cleanup-temp` command is scheduled daily at 17:00 UTC and removes only regular files matching the legacy `tmp_*.jpg` or `tmp_manual_*.jpg` patterns after 24 hours. It canonicalizes the configured `EMS2_IDENTITY_TEMP_DIR` (default `storage/identity`), never traverses directories, and reports aggregate counts without paths. Tests use synthetic files and verify the allowlist, age cutoff, nested-directory preservation, and redacted CLI output. The actual production path still needs confirmation against the hosting storage layout.

The Rust `farmasi:cleanup` command runs daily at 17:10 UTC and uses an atomic cache lock that also covers deliberate manual runs. It transactionally deletes pharmacy activities older than 14 days and removes quiz questions only for completed passed/failed sessions; missing optional tables are skipped, and pending/incomplete sessions are preserved. CLI output is limited to delete counts and errors are redacted. Synthetic MySQL/CLI coverage exercises missing tables and each retention condition.

The shared frontend `Button` variants follow the visual/accessibility patterns documented by [Rust/UI](https://rust-ui.com), including semantic variants, visible keyboard focus, disabled state, and consistent sizes. The interface is implemented in Rust with Dioxus; generated browser glue is a build artifact, not application source.

The scaffold's decorative WebGPU terrain and its TypeScript/WGSL implementation were not EMS2 features. They have been removed; application frontend, routing, authorization, validation, database access, business rules, scheduler, and server are Rust source.

## Programmer Roxwood authorization slice

The Medical Center records monitor uses one shared Rust policy for server access and dashboard navigation: Programmer Roxwood is allowed regardless of division, Executive is allowed, and other divisions are denied. The page selects only sync-run metadata and aggregate sync-state counts; it does not select patient names, payloads, or error text. Synthetic MySQL tests exercise the policy through the dashboard projection, direct page route, and manual pull action, including Programmer Roxwood with an unrelated division. The manual action is a CSRF-protected POST and applies the same server-side policy. Permission parity for other dashboard/sidebar entries remains pending; see the feature matrix.

## Medical Center upstream client slice

Rust now has typed configuration and an upstream-only client for the fixed HTTPS Medical Center Roxwood endpoint. It requires the server-side API key, checks response success and JSON shape, follows pagination up to a configured cap (failing instead of accepting a truncated result), filters to Roxwood, deduplicates remote IDs, and only builds detail links from safe IDs. Synthetic HTTP tests verify pagination, key header, filtering/deduplication, cap behavior, and missing-key behavior. No live API request was made. The `medical-center:pull` CLI command and monitor POST action share the complete-fetch, normalize, and import flow. Fetch pagination must finish before the import is called, and upstream fetch failures create a redacted stale-status/audit update without invoking delete-missing. The importer also mirrors the PHP cron's automatic disciplinary reduction requests and, when the feature tables/settings are present, queues validation for newly created records from the last seven days. These side effects are covered with synthetic MySQL fixtures; no AI provider call is made by the importer tests. The monitor and CLI flows now cover the PHP pull cron's import, stale state, audit, delete-missing, disciplinary, and validation-enqueue behaviors, though wider job/worker parity is still pending.

The Rust target also has a normalizer for nested patient, operation, team, and medical fields, including JSON-string team payloads, Jakarta timestamp conversion, deterministic record-code fallback, Aldrete text, and escaped legacy result HTML. Synthetic fixtures cover gender/type normalization, role-based DPJP/assistant extraction, the legacy creator-score fallback, invalid dates, and XSS escaping. A batch staff resolver reads only Roxwood `user_rh` matches, requires a unique identity match, caches lookups during the batch, and fills DPJP/assistant/creator links. The importer writes integration/mirror rows, assistant pivots, delete-missing, automatic disciplinary reduction requests, and conditional AI validation enqueues. The initial successful snapshot and sync-run audit row commit together; failures roll back mirror/side-effect writes, then mark existing data stale and write a redacted failure audit. Remote-ID replacement and uniqueness-conflict rollback are covered with synthetic fixtures. The shared `pull_snapshot` function powers the scheduled CLI command and authorized monitor POST, and a shared two-hour atomic cache lock prevents manual/CLI overlap. The PHI-bearing normalized model intentionally does not implement `Debug` or serialization to reduce accidental exposure. The medical validation worker/provider, other EMS2 cron jobs, and broad feature parity remain pending.

Without displaying any hashes or row values, an aggregate check against the isolated restored baseline classified all stored `user_rh.pin` hashes as bcrypt formats supported by Laravel for Rust. A synthetic PHP-style `$2y$` fixture is covered by a Rust test. This does not change existing hashes. The confirmation flow currently stores the submitted PIN in the server session; the Rust implementation must review this behavior and avoid exposing it in logs or client props, with any safer reauthentication change documented.

## Database baseline

The supplied `database/fouf9972_ems.sql` exists (113,530,142 bytes) and has MySQL/MariaDB-style DDL. It was successfully restored into a newly initialized, isolated local MySQL 8.0.46 staging instance, not a pre-existing or production database. The schema inventory is recorded in [`EMS2_SCHEMA_BASELINE.md`](EMS2_SCHEMA_BASELINE.md). Exact row counts and per-table SHA-256 checksums were recorded in permission-restricted local files, not the repository. Production engine/version and hosting database version are not yet verified.

Do not run target migrations against the restored baseline until the schema diff is reviewed. Do not use real patient data in test assertions or visible output. A schema-preservation and checksum report must be generated after the import is complete.

The scaffold's unrelated `users` table and generic account seeder have been removed; the framework session and cache migrations remain. The EMS2 baseline uses `user_rh` for accounts and has no `users` table. The selected session driver requires the session table; scheduled/manual Medical Center, pharmacy cleanup, and overlapping scheduler jobs require shared atomic cache locks, so the `cache_locks` table is required when `CACHE_STORE=database`. Review these additive framework tables against the production schema before deployment. None of these migrations has been run against the restored EMS2 baseline.

## Runtime and dependency baseline

- Rust/Cargo `1.100.1`; package `rust-version = "1.99"`; `rust-toolchain.toml` pins the installed stable toolchain and required formatter/linter components.
- Dioxus `0.7.10`; build the Rust frontend with a matching Dioxus CLI.
- Laravel for Rust `0.2.0`, a beta framework; keep its exact resolved lockfile and document upgrade risk.
- Source dump format indicates MySQL/MariaDB. Framework `0.2.0` documents and supports its `database-mysql` feature; the scaffold feature and safe example configuration now select MySQL. A local MySQL `8.0.46` instance is available for isolated staging. Production engine/version still needs verification.
- The initial scaffold enabled Redis and SQS. Neither has yet been mapped to a legacy EMS2 integration, so they are no longer enabled. Re-add a driver only when a feature-level inventory proves it is required; the legacy AI queue currently has database-backed artifacts.
- PHP and Composer happen to be installed on the developer host, but must not be introduced as target build, test, or runtime dependencies.
- A read-only request to the production domain returned HTTP 200 and LiteSpeed/PHP response headers. The actual hosting package is not identified. See [`PORTABLE_RUST_DEPLOYMENT.md`](../deployment/PORTABLE_RUST_DEPLOYMENT.md); deployment readiness is unverified.

## Checks run on the current working tree

- `cargo fmt --all --check`: passed.
- `cargo clippy --all-targets -- -D warnings`: passed.
- `APP_ENV=testing DB_CONNECTION=mysql DATABASE_URL=mysql://root@127.0.0.1:34306/ems2_test FARMASI_TEST_DATABASE_URL=mysql://root@127.0.0.1:34306/ems2_farmasi_test EMS2_LEAVE_TEST_DATABASE_URL=mysql://root@127.0.0.1:34306/ems2_leave_test EMS2_PROFILE_DOCS_TEST_DATABASE_URL=mysql://root@127.0.0.1:34306/ems2_profile_docs_test cargo test --locked -- --test-threads=1`: passed (106 tests across unit, account PIN, auth, registration, pharmacy, cleanup, HR, private documents, Medical Center integration/import/authorization, and route coverage; all database fixtures are synthetic).
- Rust frontend checks passed: `cd frontend && cargo test --locked`, `cargo clippy --locked --target wasm32-unknown-unknown -- -D warnings`, and `dx build --platform web --release` using Dioxus CLI 0.7.10.
- Current release build: `cargo build --release --locked --target-dir /tmp/ems2-migration-staging/build` passed on local x86_64 Linux/glibc 2.39.
- Release server smoke: current bundle and `target/release/ems2_rust` start on `127.0.0.1:8080` using synthetic `ems2_preview_test` and in-memory sessions. `/login`, Dioxus JS/WASM/CSS, and `/dioxus/` returned HTTP 200; `/` and `/dioxus/dioxus` redirected to `/login`; guest refreshes of protected Rust routes redirected to login. The existing Cloudflare Tunnel then returned HTTP 200 for the same release page and assets at `https://ems2-rust.saijaan.my.id/`. This verifies the temporary preview tunnel, not the separate production host/package or production readiness.

These checks validate only the implemented slices. They do not establish complete EMS2 parity, the full role/page authorization matrix, registration/upload/export coverage, all jobs/cron processes, browser automation, migration compatibility, comprehensive security, or production-host readiness. Those gates remain pending for features in the matrix.

## Required per-feature matrix

For every entrypoint and shared helper, add one row with: legacy file and URL/action; roles and guard; tables/columns and query/write behavior; business invariants and side effects; screen; request inputs and response/output; sensitivity class; Rust route/handler/model/job; and parity tests. An entry remains pending until the database and authorization behavior is verified with synthetic fixtures or isolated staging data.

## Pharmacy auto-offline countdown slice

`GET /actions/get_farmasi_deadline.php` now has a Rust handler for authenticated staff. It reads only the caller's `user_farmasi_status` row, applies a 30-per-minute user rate limit, and returns positive remaining seconds only for an online session with a future auto-offline deadline. Offline, missing, and expired deadlines return `{ "active": false }`; the timestamp itself is never sent. Responses carry `Cache-Control: no-store, no-cache, must-revalidate`. Synthetic MySQL HTTP tests cover authenticated/unauthenticated access, active/offline/expired states, payload shape, and cache headers. This closes the countdown endpoint row only; pharmacy pages and related status/session workflows remain pending.

## Pharmacy fairness status slice

`GET /actions/get_fairness_status.php` is ported as a read-only Rust JSON handler. It scopes the status field to the authenticated user, aggregates current-day sales for online pharmacy users, and reports `blocked=true` only when the caller is online and at least ten transactions ahead of the lowest-count online user. The threshold and conditional response fields match the legacy endpoint, and the response is marked no-store. Synthetic MySQL tests cover the threshold, below-threshold behavior, offline caller, response data, and session guard. Pharmacy status changes, sales, and fairness workflows beyond this endpoint remain pending.

## Pharmacy settings read slice

`GET /actions/get_farmasi_settings.php` now returns the first global pharmacy settings row and the legacy `can_edit` division decision. The Rust implementation preserves the no-row defaults and `HH:MM:00` duration projection, and performs no writes. Synthetic MySQL tests verify returned values, missing-row defaults, all four allowed division labels, a denied division, and the login guard. The corresponding settings write is covered in the settings update slice below.

## Pharmacy sales cooldown slice

`GET /actions/get_global_cooldown.php` now reads the latest current-day sale for authenticated users and reports a 60-second cooldown only when that sale belongs to the caller and is still within the cooldown window. It suppresses cooldown during the legacy Jakarta peak windows (15:00–18:00 and 21:00–03:00), preserves `last_by`, `server_now`, and `cooldown_until` on the active response, and sends no-store headers. Database/query errors return a redacted 503 payload. Synthetic tests cover peak boundaries, ownership, expiry, empty-day state, and authentication. The sale creation/workflow and broader pharmacy parity remain pending.

## Pharmacy status and automatic shift closure slice

`GET /actions/get_farmasi_status.php` now reads the authenticated user's status and first closes the user's active shift when `max_duty_minutes` has elapsed. The setting and eligible shift are read before opening a transaction; no transaction is started when there is no expired shift. When a shift expires, status, session end, and the activity audit row are written atomically. Missing settings table or a zero limit disables auto-offline, and a missing status row returns `offline`. Synthetic MySQL HTTP tests use a dedicated `ems2_farmasi_test` database without the framework's wrapping test transaction, avoiding MySQL's implicit commit behavior for fixture DDL.

## Pharmacy online-medics listing slice

`GET /actions/get_online_medics.php` now returns online pharmacy staff only within the caller's active unit unless `can_view_all_units` is set. It runs the shared all-users auto-offline logic first, then aggregates daily revenue/counts/40% bonus, all-time transactions, current-week transactions, online duration, and join duration. It preserves ascending daily transaction/revenue ordering and the legacy role/division/position labels. Synthetic MySQL tests cover Roxwood/Alta isolation and values derived from synthetic sales and shifts. Pharmacy UI integration remains pending.

## Pharmacy online/offline status toggle slice

`POST /actions/toggle_farmasi_status.php` now validates the JSON status, serializes capacity and cooldown checks by locking the settings row, and writes status/session changes transactionally. Capacity excludes the caller; cooldown uses the last ended shift and rounds remaining time up to whole minutes. Going online creates a new numbered shift only when no open shift exists; going offline closes active shifts with `manual_offline` and the acting user ID. Capacity/cooldown rejections leave state unchanged. Activity logging occurs after the transaction and remains non-fatal, matching the PHP action. Invalid status and database errors return generic JSON failures, with database details redacted. Synthetic tests cover status validation, offline close metadata, capacity and cooldown, re-online numbering, open-session uniqueness, and the authentication guard. Pharmacy UI integration remains pending.

## Pharmacy forced-offline action slice

`POST /actions/force_offline_medis.php` now validates the target ID and non-empty reason, then transactionally changes the target status, closes the latest open shift with the actor ID, inserts the force log, and delivers the inbox notification. Actor identity and reason are HTML-escaped in the notification. The activity row is written after commit and failures are non-fatal; errors returned to clients are generic and details are redacted. The source action permits any authenticated user, and the Rust route preserves that server guard. Synthetic MySQL tests cover validation, status/session/log/inbox writes, notification escaping, activity audit, and authentication.

## Pharmacy settings update slice

`POST /actions/save_farmasi_settings.php` now enforces the same normalized division allowlist as the legacy action. It accepts the legacy time formats, rounds any seconds up to a minute, clamps negative numeric settings to zero, upserts settings row 1 with the actor ID, and writes a non-fatal activity record. Invalid durations and unauthorized divisions return the source-compatible JSON messages without changing settings. Synthetic tests cover authorization, invalid duration, numeric clamping, duration rounding, persisted values, audit activity, and authentication. Pharmacy UI integration remains pending.

## Pharmacy duty-limit polling slice

`GET /actions/check_farmasi_duty_limits.php` now runs the shared auto-offline check for the caller, reports the active session duration and configured limit, and returns remaining cooldown time based on the latest ended session. It preserves the legacy floor for current-session minutes, the `max_duty_time` reason, and ceiling for remaining cooldown minutes. Responses disable caching, and errors return a redacted JSON failure. Synthetic tests cover duration/limit/cooldown fields, headers, and session guard. Pharmacy UI integration remains pending.

## Pharmacy activity heartbeat slice

`POST /actions/ping_farmasi_activity.php` now updates only the authenticated user's `last_activity_at` field and returns an empty 204 response. Guests also receive 204 without a write, matching the legacy heartbeat. CSRF middleware is excluded for this route because the existing same-origin heartbeat request does not send a token. Synthetic tests verify the timestamp write and both authenticated and guest responses.

## Pharmacy duty confirmation and offline selection slices

`POST /actions/confirm_farmasi_online.php` now transactionally keeps the caller online, resets confirmation/activity timestamps, clears `auto_offline_at`, and marks only `check_online` notifications as read. `POST /actions/set_farmasi_offline.php` transactionally sets status offline, records `auto_offline_at`, and deletes all caller notifications, preserving the legacy session-row behavior. Both return plain-text `OK` on success and empty 401/500 responses for unauthenticated or failed requests. Synthetic MySQL tests verify selective notification updates/deletion, status timestamps, responses, and authentication.

## Pharmacy timeout and notification actions

`POST /actions/auto_offline_farmasi.php` now transactionally sets the caller offline, resets the session number, and closes all open shifts with `auto_offline`; the activity row is written after commit and remains non-fatal. `GET /actions/check_farmasi_notif.php` now returns only the latest unread `check_online` message while the caller is online, enforces the 30-per-minute user limit, and disables caching. Guests and offline users see no modal. Synthetic MySQL tests cover auto-offline writes, notification visibility, no-store headers, and guest responses.

## Pharmacy recap export slice

`GET /actions/export_rekap_farmasi.php` now generates the legacy HTML-backed `.xls` download with the supported daily, rolling-week, monthly, and custom date ranges. Medic export is caller-scoped unless `show_all=1`; `all` exports all sales. Legacy consumer identifiers are normalized, output text is HTML-escaped, and formula-like text is neutralized for spreadsheet safety. Synthetic tests cover filtering, headers, output normalization/escaping, and invalid export values; date-range unit tests cover week boundaries and custom-date validation. The pharmacy export controls are not yet integrated into the Rust UI.

## Pharmacy recap screen slice

The Dioxus route `/dashboard/rekap_farmasi.php` now renders online medic metrics from the authenticated legacy feed and provides `.xls` export controls for supported ranges. The page request enforces trainee/training and active-cuti restrictions, and the dashboard only exposes its navigation link to eligible users. Sales history, create/delete, and quiz core flows are now ported; photo identity attachment, fairness warning, sale corrections, and other workflows remain pending. This screen is still a partial port, not full pharmacy parity.

The recap screen now also reads filtered transaction history from `GET /api/ui/pharmacy-sales`. It retains the PHP page's current-week default, date-range choices, caller-only default, `show_all=1` behavior, and effective-unit filter. The endpoint is guarded against trainee/training positions and active cuti; synthetic MySQL tests cover caller and unit scopes. The Dioxus table now submits selected sale IDs with a CSRF token to `POST /actions/delete_pharmacy_sales.php`. The Rust action validates a non-empty list of at most 100 positive distinct IDs, rejects trainee/training and active-cuti users, and deletes only matching caller-name rows in the effective unit; it records an aggregate activity entry after deletion. Synthetic MySQL HTTP tests cover owner/unit isolation, activity logging, and trainee denial. Sale creation, adjustment, package selection, quiz, and other page interactions remain pending.

The Dioxus page now loads effective-unit packages and a one-use session transaction token from `GET /api/ui/pharmacy-sales-form`, then submits selected packages to `POST /actions/store_pharmacy_sale.php`. Rust validates the caller profile, normalizes Citizen ID, checks the active consumer blacklist, verifies package ownership/unit, enforces the per-user 10-second and configured online cooldowns, locks online capacity during the transaction, prevents duplicate daily Citizen ID sales, and checks the 30/10/10 daily item ceilings with an explicit legacy override. Package rows and online status/session creation commit atomically; custom-package selection creates one aggregated `Paket Custom` row. Existing PHP disables its cooperation pricing branch (`$salesHasCooperationColumns = false`), so it is not active legacy behavior. Synthetic MySQL HTTP tests cover multi-package and custom rows, normalization, blacklist, duplicate/day limits, override, capacity, and session creation. Photo identity attachment, the non-blocking fairness warning, sale correction, and other page interactions remain pending, so the overall recap page is still partial.

## Pharmacy weekly quiz slice

The three legacy quiz endpoints now run in Rust and preserve their `.php` URL contract: state retrieval creates or resumes the caller's 10-question session; answer submission accepts only A–E, locks the caller-owned question, keeps the first answer, reveals the correct choice after submission, and finalizes the 7/10 pass result and weekly score atomically; early finish counts unanswered questions as wrong and consumes the current 06:00/18:00 WIB slot. Question options are randomized into per-session snapshots, and unanswered question keys are not exposed in the JSON response. The Dioxus page presents the quiz, answer review, weekly ranking, personal points, season history, and early-finish action using the Rust UI button component.

Prior positive-score weeks are finalized idempotently with the legacy tie-break order. Added the `farmasi:quiz-finalize-weekly` Rust CLI command and a Sunday 23:30 UTC schedule (Monday 06:30 WIB), after the weekly slot boundary changes. Four synthetic MySQL HTTP tests verify session creation, hidden answer keys, complete correct scoring, early finish, authenticated access, winner tie-break, and repeated finalization. Remaining validation includes production schema compatibility against the restored baseline, broader randomized/reuse boundary tests, and deployed scheduler/cache configuration; quiz migration does not change EMS2 tables.

## Dioxus artifact and refresh-path diagnosis

The deployment URL was serving a stale Dioxus bundle: `/dioxus/` had a 09:17 UTC Last-Modified timestamp and its entrypoint referenced older PIN behavior, while new assets were only in Dioxus' target directory. `dx build` does not install those assets into `public/dioxus`; the Rust `tools/frontend-build` packager runs the pinned Dioxus CLI bundle command, clears stale web artifacts, and installs the current index and assets. CI and deployment instructions use this command. The login screen now mirrors the source contract: login accepts numeric PINs of 1–32 digits (the PHP login handler did not impose a fixed length), while registration still requires four digits. The root route redirects to `/login`, `/dioxus/dioxus` redirects to `/login`, `/dioxus/` serves the static shell, and clean Rust page routes have refresh handlers. After starting the local Rust release on port 8080 with an isolated synthetic database, the public Cloudflare URL returned HTTP 200 for `/login` and the current JS/WASM/CSS assets; root, the duplicate Dioxus path, and protected page refreshes resolved to `/login` for a guest. The supplied Cloudflare screenshot showed the service URL set to `https://localhost:8080`; deployment documentation now records the required `http://localhost:8080` setting for an HTTP Rust listener. No account data was used. HTTP checks passed, but visual screenshot capture was unavailable because this session has no browser screenshot tool.

## EMS2 restored staging baseline and leave request slice

The local SQL dump was restored into isolated MySQL schema `ems2_staging_baseline_20261204`; no production database was contacted. The restore contains 131 base tables and 265,838 rows. Column, index, foreign-key, exact-row-count, and SHA-256 table snapshots are recorded in the migration baseline artifacts. The original readable schema baseline is retained separately. Target-host schema/version comparison remains pending.

The Dioxus `/hr/leave-requests` page and Rust handlers support authenticated cuti/resign submission, caller-scoped history, and manager pending queues. Cuti dates are parsed strictly in Jakarta time; invalid dates, reversed periods, and past starts are rejected, and duration is inclusive. The manager approval slice supports approve/reject for both request types. Cuti approval requires a 20-character manager response; rejection requires a reason. Decisions lock the pending request and update the request, affected `user_rh` leave/employment fields, and `account_logs` in one transaction. Resign approval disables the account and deletes remember tokens.

The Dioxus `/hr/leave-tracking` manager view now lists up to 500 users with active/scheduled/completed cuti status, latest cuti status, approved request counts, status and batch filters, and aggregate counts. It has a manager-only early-return action. The return action locks the target row, computes inclusive days used in Jakarta time, updates `user_rh` and the latest matching approved request, writes `account_logs`, and commits atomically. Legacy optional return-history columns are detected before writing. The old local file log is not used.

The Dioxus `/hr/leave-history` page and `/api/ui/leave-history` now reproduce the legacy history summaries, approved leave rows, return person/date, early-return fallback, and resign rows. Read access follows the source Human Resource division grants (including Human Capital, Executive, Secretary, and the Programmer Roxwood bypass). Manager role gates status editing. Historical status correction locks the request and related user, writes status-change and approval metadata, synchronizes current leave or resignation account state, revokes remember tokens for approved resignation, and writes `account_logs` in one transaction. Synthetic tests cover history access, summaries, early-return fields, state transitions, token revocation, and audit writes.

The Rust detail endpoint `/api/ui/leave-request-detail` now implements the PHP action handler's cuti/resign detail lookups, with the GET `.php` path retained as a compatibility alias. The Dioxus request page exposes detail links that survive refresh and shows the source-relevant request, employee, approver, reason, correction, and early-return fields. Unlike the source handler, which allowed any logged-in user to fetch an arbitrary numeric request ID, Rust limits details to the request owner and manager approval roles, returning 404 for another employee's request to avoid disclosing its existence. Synthetic MySQL tests cover both request types, owner and manager access, the compatibility route, malformed or unknown IDs, and field projection. Broader HR administration remains pending.

## Clean login URL and tunnel smoke check

Laravel Rust's auth middleware sends guests to the route registered by `#[laravel::auth::page(login)]`. That handler is registered at `/login`; the old path redirects there and preserves unit and active-device confirmation state. The release preview uses an isolated synthetic test database and in-memory sessions. See the Dioxus artifact and refresh-path diagnosis above for the current local and Cloudflare HTTP smoke results. No production account was used.
