# EMS2 staging schema/data baseline

- Source: local dump `database/fouf9972_ems.sql` (not copied into this repository).
- Restore target: isolated local MySQL schema `ems2_staging_baseline_20261204`.
- Server: MySQL 8.0.46-0ubuntu0.24.04.5 ((Ubuntu)); server charset/collation `utf8mb4` / `utf8mb4_0900_ai_ci`.
- Restore completed successfully from the 113,530,142-byte source dump; exact row total: 265,838.
- Base tables: 131; columns: 1614; index columns: 629; foreign-key columns: 103; views: 0; triggers: 0.
- Checksums are SHA-256 over the MySQL batch/TSV serialization of each table, ordered by primary key; tables without a primary key are ordered by every column. Hashes include table and column names. Row contents are not stored in these artifacts.
- Column, index, foreign-key, exact row-count, and digest records are in the adjacent TSV files.
- This is the restored baseline only. Target-host engine/version compatibility, post-migration schema/data comparison, and production checksums remain pending.
