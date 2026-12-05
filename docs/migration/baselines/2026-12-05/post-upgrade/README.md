# Rust migration upgrade check

`ems2_rust_upgrade_dec05` is a disposable local clone of the source baseline in the parent directory. The clone was made with `mysqldump --single-transaction --quick`; before migration, all 131 table row counts and `CHECKSUM TABLE` values matched the source baseline exactly.

Command run against this clone only:

```sh
DB_CONNECTION=mysql DATABASE_URL=mysql://root@127.0.0.1:43306/ems2_rust_upgrade_dec05 SESSION_DRIVER=memory cargo run --locked -- migrate --force --no-interaction
```

Seven migrations completed. After migration:

- All 131 source tables remained present; none were removed.
- Exact row counts and `CHECKSUM TABLE` values on every source table were unchanged.
- Nine framework/application tables were added: cache, cache_locks, consumer_name_correction_logs, failed_jobs, job_batch_jobs, job_batches, jobs, migrations, and sessions.
- Forty-eight columns were added, all on those new tables; no existing source column was added, removed, or modified.
- Twenty-four index-column entries were added on those new tables; no existing source index was changed or removed.
- No source foreign-key relationship was removed or changed.

Full post-migration table, column, index, foreign-key, exact row-count, and checksum snapshots are in this directory. This proves only the current seven Rust migrations against a local copy of this dump; it does not prove all legacy workflows or production hosting readiness.
