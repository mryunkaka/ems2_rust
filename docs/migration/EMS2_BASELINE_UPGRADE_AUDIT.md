# EMS2 baseline upgrade audit

Date: 2026-12-05 UTC
Engine: MySQL 8.0.46-0ubuntu0.24.04.5 (Ubuntu)

## Procedure

The restored baseline `ems2_migration_baseline` was cloned locally to the isolated `ems2_migration_upgrade_audit` schema. The clone was checked against all 131 source tables before running the target application's compiled Laravel for Rust migration set. The original restored schema was not modified. The comparison files containing per-table local verification flags are under the ignored `target/ems2-baseline/` directory; no row values or digests are published.

The source-to-clone check before migration found identical exact row counts and MySQL `CHECKSUM TABLE ... EXTENDED` results for all 131 tables, totaling 265,838 rows. The clone then ran all 7 registered migrations. Running `migrate` a second time reported no pending migrations.

## Upgrade results

- The 131 baseline tables remain present; no baseline table was dropped.
- All 265,838 rows across the original tables remain. Per-table exact row counts and SHA-256 digests over the original ordered columns match the pre-migration baseline: 0 row-count mismatches and 0 digest mismatches.
- No original table columns, column definitions, indexes, or foreign keys were added, dropped, or changed by this migration run.
- The migration set added 9 tables: `cache`, `cache_locks`, `consumer_name_correction_logs`, `failed_jobs`, `job_batch_jobs`, `job_batches`, `jobs`, `migrations`, and `sessions`. The migration tracking table contains 7 migration records.
- The final clone has 140 base tables, 1,662 columns, 653 index entries, and 103 foreign keys; it has no views or triggers. All 24 added indexes belong to the new tables.

## Empty-database check and deployment sequence

All 7 migrations also ran successfully on a separate empty local MySQL schema; the second run reported no pending migrations. That schema has 17 tables after migration but does not contain the 131 EMS2 legacy tables or `user_rh`. This verifies the additive migration set itself, not a standalone fresh EMS2 installation.

The EMS2 deployment path therefore requires an existing EMS2 schema/data backup restored into the intended database before running the Rust migrations. Do not point the application at a bare empty schema and treat it as a complete EMS2 database. Production backup/restore, target-host engine/version matching, full feature parity, and production migration approval remain pending.

No production database, DNS, or live service was touched.
