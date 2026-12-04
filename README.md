# EMS2 Rust migration

EMS2 is being migrated from its PHP application to a Rust backend built with Laravel for Rust, with React, TypeScript, and Inertia for the frontend. Node.js is used for frontend dependencies and asset builds only. Do not add a PHP/Composer runtime, a Node backend, or a Node SSR service.

## Migration status

This repository contains partial Rust implementations for EMS2 authentication/session foundations and the Medical Center monitor/pull flow, alongside the MySQL schema baseline and Programmer Roxwood invariant. The 356-file feature inventory is not audited end-to-end; most features remain pending or partial, and the application is not feature-complete or production-ready. Track the per-file work in [`docs/migration/EMS2_FEATURE_MATRIX.tsv`](docs/migration/EMS2_FEATURE_MATRIX.tsv) and the evidence/pending gates in [`docs/migration/EMS2_AUDIT.md`](docs/migration/EMS2_AUDIT.md).

The restored schema is documented in [`docs/migration/EMS2_SCHEMA_BASELINE.md`](docs/migration/EMS2_SCHEMA_BASELINE.md). No row data is in this repository. Local data-derived row counts and table checksums must remain access-restricted and outside Git.

## Toolchain

- Rust `1.100.1` with `rustfmt` and `clippy`, pinned in `rust-toolchain.toml`.
- Laravel for Rust `0.2.0`, with dependencies pinned by `Cargo.lock`. This framework release is beta; review its version-matched documentation under the installed crate before using APIs.
- Node `24.22.1` pinned in `.nvmrc`, with frontend dependencies pinned by `package-lock.json`.
- MySQL driver enabled. Use a MySQL/MariaDB version compatible with the source schema and verify the production host engine before deployment.

## Local development

Copy `.env.example` to `.env` and set credentials for a dedicated local database. Never use production credentials or point tests at production. Build frontend assets with `npm ci && npm run build`; run the Rust application with `cargo run`. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` against an isolated test database.

## Deployment

See [`docs/deployment/PORTABLE_RUST_DEPLOYMENT.md`](docs/deployment/PORTABLE_RUST_DEPLOYMENT.md). The current production host/package has not been shown to support a persistent Rust binary, so the guide is preparation only and no cutover is approved.
