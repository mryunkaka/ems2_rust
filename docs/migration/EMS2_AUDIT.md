# EMS2 migration audit

## Scope and current state

Source: `/mnt/data/projects/workspace/ems2`

Target: this repository, Laravel for Rust `0.2.0` (Cargo.lock pins resolved dependencies).
Source entrypoint inventory: 356 PHP files in the application tree, excluding vendor, node_modules, storage, logs, and upload data. The source uses PHP file-based entrypoints rather than a Laravel `routes/` and `app/` tree. Target currently contains only the unmodified Laravel for Rust welcome/API scaffold; no EMS2 feature parity is implemented yet.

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

The Rust target now has an `user_rh` provider, Inertia login screen, compatibility POST URL, normalized-name bcrypt matching, 5/15-minute IP and name/IP rate limits, authenticated dashboard placeholder, and session logout. Synthetic MySQL HTTP tests cover a successful login/dashboard request and a wrong PIN. The logout URL uses POST to retain CSRF protection; the PHP version accepts GET. EMS2 registration/uploads, remember-device tokens and other-device confirmation, cuti state, intended-event redirects, profile prerequisites, detailed session projection, and full dashboard/page guards remain unimplemented. Remember-login cookies are not issued. Do not treat authentication as parity-complete; corresponding feature-matrix rows remain partial.

## Programmer Roxwood authorization slice

The Medical Center records monitor uses one shared Rust policy for server access and dashboard navigation: Programmer Roxwood is allowed regardless of division, Executive is allowed, and other divisions are denied. The read-only page selects only sync-run metadata and aggregate sync-state counts; it does not select patient names, payloads, or error text. Synthetic MySQL tests exercise the policy through both the dashboard projection and direct route, including Programmer Roxwood with an unrelated division. The PHP page's manual GET-pull action and the rest of its dashboard/sidebar permission matrix are not implemented yet; see the feature matrix.

## Medical Center upstream client slice

Rust now has typed configuration and an upstream-only client for the fixed HTTPS Medical Center Roxwood endpoint. It requires the server-side API key, checks response success and JSON shape, follows pagination up to a configured cap (failing instead of accepting a truncated result), filters to Roxwood, deduplicates remote IDs, and only builds detail links from safe IDs. Synthetic HTTP tests verify pagination, key header, filtering/deduplication, cap behavior, and missing-key behavior. No live API request was made. This client does not write the local mirror or implement the cron's validation/disciplinary side effects, stale marking, sync-run audit, or delete-missing behavior. The cron remains partial; any delete-missing step must only run after a complete successful import transaction.

The Rust target also has a normalizer for nested patient, operation, team, and medical fields, including JSON-string team payloads, Jakarta timestamp conversion, deterministic record-code fallback, Aldrete text, and escaped legacy result HTML. Synthetic fixtures cover gender/type normalization, role-based DPJP/assistant extraction, the legacy creator-score fallback, invalid dates, and XSS escaping. A batch staff resolver reads only Roxwood `user_rh` matches, requires a unique identity match, caches lookups during the batch, and fills DPJP/assistant/creator links. A synthetic MySQL snapshot-import test covers local mirror/integration upserts, assistant pivots, delete-missing, sync-run audit, and rollback after a uniqueness conflict. The mirror import and audit row are committed in one transaction; failed runs are marked stale and receive a redacted audit row after rollback. The `medical-center:pull` CLI command now connects fetch, normalization, and import, and records a redacted failure audit when fetching fails. The Laravel scheduler invokes it every five minutes with a two-hour overlap lock; deployment still needs the standard scheduler runner, and the monitor's manual web action is pending. The PHP cron's validation-queue and disciplinary-reduction side effects are also pending, so the cron remains partial. The PHI-bearing normalized model intentionally does not implement `Debug` or serialization to reduce accidental exposure.

Without displaying any hashes or row values, an aggregate check against the isolated restored baseline classified all stored `user_rh.pin` hashes as bcrypt formats supported by Laravel for Rust. A synthetic PHP-style `$2y$` fixture is covered by a Rust test. This does not change existing hashes. The confirmation flow currently stores the submitted PIN in the server session; the Rust implementation must review this behavior and avoid exposing it in logs or client props, with any safer reauthentication change documented.

## Database baseline

The supplied `database/fouf9972_ems.sql` exists (113,530,142 bytes) and has MySQL/MariaDB-style DDL. It was successfully restored into a newly initialized, isolated local MySQL 8.0.46 staging instance, not a pre-existing or production database. The schema inventory is recorded in [`EMS2_SCHEMA_BASELINE.md`](EMS2_SCHEMA_BASELINE.md). Exact row counts and per-table SHA-256 checksums were recorded in permission-restricted local files, not the repository. Production engine/version and hosting database version are not yet verified.

Do not run target migrations against the restored baseline until the schema diff is reviewed. Do not use real patient data in test assertions or visible output. A schema-preservation and checksum report must be generated after the import is complete.

The scaffold's unrelated `users` table and generic account seeder have been removed; its session table migration remains. The EMS2 baseline uses `user_rh` for accounts and has no `users` table. Keep session/cache/queue tables only if the selected production drivers require them, after their additive schema and operational impact are explicitly reviewed. None of these migrations has been run against the restored EMS2 baseline.

## Runtime and dependency baseline

- Rust/Cargo `1.100.1`; package `rust-version = "1.99"`; `rust-toolchain.toml` pins the installed stable toolchain and required formatter/linter components.
- Node `24.22.1`, npm `11.19.1`; `.nvmrc` pins Node for local setup.
- Laravel for Rust `0.2.0`, a beta framework; keep its exact resolved lockfile and document upgrade risk.
- Source dump format indicates MySQL/MariaDB. Framework `0.2.0` documents and supports its `database-mysql` feature; the scaffold feature and safe example configuration now select MySQL. A local MySQL `8.0.46` instance is available for isolated staging. Production engine/version still needs verification.
- The initial scaffold enabled Redis and SQS. Neither has yet been mapped to a legacy EMS2 integration, so they are no longer enabled. Re-add a driver only when a feature-level inventory proves it is required; the legacy AI queue currently has database-backed artifacts.
- PHP and Composer happen to be installed on the developer host, but must not be introduced as target build, test, or runtime dependencies.
- A read-only request to the production domain returned HTTP 200 and LiteSpeed/PHP response headers. The actual hosting package is not identified. Node.js support alone does not establish persistent Rust binary, process supervision, MySQL, worker, cron, or TLS support. See [`PORTABLE_RUST_DEPLOYMENT.md`](../deployment/PORTABLE_RUST_DEPLOYMENT.md); deployment readiness is unverified.

## Checks run on the current working tree

- `cargo fmt --check`: passed.
- `cargo clippy --all-targets -- -D warnings`: passed.
- `cargo test`: passed (14 unit tests, 1 API test, 2 synthetic login/session/lockout HTTP tests, 3 synthetic Medical Center API client tests, 1 synthetic Medical Center staff-resolution MySQL test, 2 Medical Center authorization/aggregate HTTP tests, 1 synthetic bcrypt-compatibility test, and 2 login-page/root-route HTTP tests) on the isolated MySQL test database.
- `npm run types:check`: passed.
- `npm run check`: passed (format, lint, and type checks).
- `npm run build`: passed.
- Current release build: `cargo build --release --locked --target-dir /tmp/ems2-migration-staging/build` passed on local x86_64 Linux/glibc 2.39.
- Release server smoke: clean startup and SIGINT shutdown; `/up`, login page, and built CSS returned HTTP 200; `/` and unauthenticated dashboard/monitor requests redirected to login. This is not a target-host test.

These results validate the login slice and current scaffold only. They are not EMS2 parity, role/page authorization matrix, registration/upload/export/job, browser automation, migration compatibility, comprehensive security, or production-host tests. Those gates remain pending for every feature in the matrix.

## Required per-feature matrix

For every entrypoint and shared helper, add one row with: legacy file and URL/action; roles and guard; tables/columns and query/write behavior; business invariants and side effects; screen; request inputs and response/output; sensitivity class; Rust route/handler/model/job; and parity tests. An entry remains pending until the database and authorization behavior is verified with synthetic fixtures or isolated staging data.
