# EMS2 staging schema/data baseline

- Source: local dump `database/fouf9972_ems.sql` (not copied into this repository).
- Restore target: isolated local MySQL schema `ems2_staging_baseline_20261204`.
- Server: MySQL 8.0.46-0ubuntu0.24.04.5 ((Ubuntu)); server charset/collation `utf8mb4` / `utf8mb4_0900_ai_ci`.
- Restore completed successfully from the 113,530,142-byte source dump; exact row total: 265,838.
- Base tables: 131; columns: 1614; index columns: 629; foreign-key columns: 103; views: 0; triggers: 0.
- Checksums are SHA-256 over the MySQL batch/TSV serialization of each table, ordered by primary key; tables without a primary key are ordered by every column. Hashes include table and column names. Row contents are not stored in these artifacts.
- Column, index, foreign-key, exact row-count, and digest records are in the adjacent TSV files.
- This is the restored baseline only. Target-host engine/version compatibility, post-migration schema/data comparison, and production checksums remain pending.

## Independent restore verification (2026-12-05)

- The dump was imported a second time into a separate local schema, `ems2_migration_baseline`, on the isolated loopback MySQL 8.0.46 instance. The import process exited successfully after reading the complete 113,530,142-byte dump.
- A read pass ran exact `COUNT(*)` queries and MySQL `CHECKSUM TABLE ... EXTENDED` for every base table. All 131 tables were readable; exact counts totaled 265,838 rows and every table returned a checksum.
- Exact per-table row counts matched the earlier restricted staging manifest in `/tmp/ems2-migration-staging/baseline/row-counts.tsv`.
- The repeat restore's local per-table count/checksum manifest and schema summary are in the ignored `target/ems2-baseline/` directory. No row values or checksums were added to the repository. This repeat read pass does not replace a target-host engine comparison or a post-migration schema/data comparison.
