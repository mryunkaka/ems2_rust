# EMS2 baseline restore: 2026-12-05

This baseline was restored from the local source dump into the isolated MySQL schema `ems2_migration_baseline_dec05` on `127.0.0.1:43306`. It is a QA/staging database; it is not production. The dump itself, credentials, and row contents are not included in this repository.

- Source dump: `/mnt/data/projects/workspace/ems2/database/fouf9972_ems.sql`
- Dump size: 113,530,142 bytes
- SHA-256: `d79f4f7cd607d2e0a6ae59c230dcc71f0293a67a41313890263ee4ff565a23f3`
- Server: MySQL `8.0.46-0ubuntu0.24.04.5`
- Restored objects: 131 InnoDB base tables, 1,614 columns, 629 index-column entries, 103 foreign-key constraints, zero views, zero triggers, zero routines, and zero scheduled events
- Exact row count across all base tables: 265,838
- Every table returned a non-NULL `CHECKSUM TABLE` value; see `counts-and-checksums.tsv`

Files:

- `tables.tsv`: storage engine, table collation, and create options
- `columns.tsv`: ordinal, column name/type, nullability, default, and extra attributes
- `indexes.tsv`: index uniqueness and ordered columns
- `foreign-keys.tsv`: foreign-key columns and referenced targets
- `counts-and-checksums.tsv`: exact row counts and the MySQL table checksum per table

`CHECKSUM TABLE` is a server-provided consistency signal, not a cryptographic per-row digest. It is useful for comparing this same restored MySQL baseline after a migration on a compatible server, but does not replace backup verification or a stronger canonical row hash. No schema restore or query was run against the production database.

The [post-upgrade snapshot](post-upgrade/README.md) verifies the current Rust migrations on a full clone of this baseline. It is intentionally separate from the immutable source snapshot above.
