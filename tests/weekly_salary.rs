use laravel::cache;
use laravel::prelude::ToSpan;

fn database_url() -> String {
    let url = std::env::var("EMS2_WEEKLY_SALARY_TEST_DATABASE_URL")
        .expect("EMS2_WEEKLY_SALARY_TEST_DATABASE_URL must use a loopback synthetic database");
    assert!(
        url.starts_with("mysql://")
            && (url.contains("@127.0.0.1:") || url.contains("@localhost:"))
            && url.ends_with("/ems2_weekly_salary_test"),
        "weekly salary fixtures may only use loopback ems2_weekly_salary_test"
    );
    url
}

#[test]
fn weekly_backfill_preserves_unit_scope_period_aggregates_and_locking() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let database_url = database_url();
        let application = app::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([
                ("APP_ENV", "testing".to_owned()),
                ("CACHE_STORE", "database".to_owned()),
                ("DB_CONNECTION", "mysql".to_owned()),
                ("DB_TIMEZONE", "+07:00".to_owned()),
                ("DATABASE_URL", database_url.clone()),
                ("SESSION_DRIVER", "memory".to_owned()),
            ])
            .create();
        application.scope(async || run_backfill_test(&database_url).await).await
    })
}

async fn run_backfill_test(database_url: &str) -> laravel::Result<()> {
    create_fixtures().await?;

    let old_unique_output = run_command(database_url);
    assert!(!old_unique_output.status.success());
    let old_unique_message = String::from_utf8_lossy(&old_unique_output.stderr);
    assert!(old_unique_message.contains("Salary backfill failed; details redacted."));
    let before = salary_count().await?;
    assert_eq!(before, 0);

    laravel::db::query!(
        "ALTER TABLE salary DROP INDEX uniq_salary, ADD UNIQUE KEY uniq_salary (medic_name, period_start, period_end, unit_code)"
    )
    .update()
    .await?;

    let output = run_command(database_url);
    assert!(
        output.status.success(),
        "weekly salary command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("periods_created=2"),
        "unexpected aggregate report: {stdout}"
    );
    assert!(
        stdout.contains("salary_rows_created=2"),
        "unexpected aggregate report: {stdout}"
    );
    assert!(!stdout.contains("Synthetic Medic"));

    let salary_rows = salary_aggregates().await?;
    assert_eq!(salary_rows.len(), 2);
    assert!(salary_rows.contains(&("alta".to_owned(), 1, 4, 3_000, 1_200)));
    assert!(salary_rows.contains(&("roxwood".to_owned(), 2, 3, 2_001, 800)));
    let future_periods: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM salary WHERE period_start = DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 7 DAY)"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(future_periods, 0);

    let rerun = run_command(database_url);
    assert!(rerun.status.success());
    assert!(String::from_utf8_lossy(&rerun.stdout).contains("periods_skipped_existing=2"));
    assert_eq!(salary_count().await?, 2);

    let lock = cache::lock("ems2:salary-generate-weekly", 10.minutes())?;
    assert!(lock.acquire().await?);
    let locked = run_command(database_url);
    lock.release().await?;
    assert!(locked.status.success());
    assert!(String::from_utf8_lossy(&locked.stdout).contains("another run holds the lock"));
    assert_eq!(salary_count().await?, 2);

    create_legacy_fixtures().await?;
    let legacy = run_command(database_url);
    assert!(
        legacy.status.success(),
        "legacy weekly salary schema failed: {}",
        String::from_utf8_lossy(&legacy.stderr)
    );
    let legacy_stdout = String::from_utf8_lossy(&legacy.stdout);
    assert!(legacy_stdout.contains("periods_created=1"));
    assert!(legacy_stdout.contains("salary_rows_created=1"));
    assert!(!legacy_stdout.contains("Synthetic Medic"));
    let legacy_aggregate: (i64, i64, i64, i64) =
        laravel::db::query!("SELECT total_transaksi, total_item, total_rupiah, bonus_40 FROM salary")
            .select_one_as::<(i64, i64, i64, i64)>()
            .await?
            .expect("legacy schema salary row should exist");
    assert_eq!(legacy_aggregate, (1, 5, 1_250, 500));
    Ok(())
}

async fn create_fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS cache_locks, salary, sales")
        .update()
        .await?;
    laravel::db::query!(
        "CREATE TABLE cache_locks (\
        `key` VARCHAR(255) NOT NULL PRIMARY KEY,\
        owner VARCHAR(255) NOT NULL,\
        expiration DATETIME(6) NOT NULL,\
        KEY cache_locks_expiration_index (expiration)\
    ) ENGINE=InnoDB"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE sales (\
        id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,\
        medic_user_id INT NULL,\
        medic_name VARCHAR(100) NOT NULL,\
        medic_jabatan VARCHAR(50) NOT NULL,\
        unit_code VARCHAR(20) NULL,\
        price INT NOT NULL,\
        qty_bandage INT NOT NULL DEFAULT 0,\
        qty_ifaks INT NOT NULL DEFAULT 0,\
        qty_painkiller INT NOT NULL DEFAULT 0,\
        created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP\
    ) ENGINE=InnoDB"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE salary (\
        id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,\
        medic_user_id INT NULL,\
        medic_name VARCHAR(100) NOT NULL,\
        medic_jabatan VARCHAR(100) NULL,\
        unit_code VARCHAR(20) NULL,\
        period_start DATE NOT NULL,\
        period_end DATE NOT NULL,\
        total_transaksi INT NOT NULL DEFAULT 0,\
        total_item INT NOT NULL DEFAULT 0,\
        total_rupiah INT NOT NULL DEFAULT 0,\
        bonus_40 INT NOT NULL DEFAULT 0,\
        UNIQUE KEY uniq_salary (medic_name, period_start, period_end)\
    ) ENGINE=InnoDB"
    )
    .update()
    .await?;
    laravel::db::query!("INSERT INTO sales (medic_user_id, medic_name, medic_jabatan, unit_code, price, qty_bandage, qty_ifaks, qty_painkiller, created_at) VALUES \
        (42, 'Synthetic Medic Roxwood', 'Medic', 'roxwood', 1001, 1, 0, 0, DATE_SUB(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 6 DAY)), \
        (42, 'Synthetic Medic Roxwood', 'Medic', 'roxwood', 1000, 1, 1, 0, DATE_SUB(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 5 DAY)), \
        (42, 'Synthetic Medic Alta', 'Medic', 'alta', 3000, 2, 1, 1, DATE_SUB(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 6 DAY)), \
        (42, 'Synthetic Medic Future', 'Medic', 'roxwood', 9000, 9, 0, 0, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 7 DAY))")
    .insert()
    .await?;
    Ok(())
}

async fn create_legacy_fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS salary, sales")
        .update()
        .await?;
    laravel::db::query!(
        "CREATE TABLE sales (\
        id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,\
        medic_user_id INT NULL,\
        medic_name VARCHAR(100) NOT NULL,\
        medic_jabatan VARCHAR(50) NOT NULL,\
        price INT NOT NULL,\
        qty_bandage INT NOT NULL DEFAULT 0,\
        qty_ifaks INT NOT NULL DEFAULT 0,\
        qty_painkiller INT NOT NULL DEFAULT 0,\
        created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP\
    ) ENGINE=InnoDB"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE salary (\
        id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,\
        medic_user_id INT NULL,\
        medic_name VARCHAR(100) NOT NULL,\
        medic_jabatan VARCHAR(100) NULL,\
        period_start DATE NOT NULL,\
        period_end DATE NOT NULL,\
        total_transaksi INT NOT NULL DEFAULT 0,\
        total_item INT NOT NULL DEFAULT 0,\
        total_rupiah INT NOT NULL DEFAULT 0,\
        bonus_40 INT NOT NULL DEFAULT 0,\
        UNIQUE KEY uniq_salary (medic_name, period_start, period_end)\
    ) ENGINE=InnoDB"
    )
    .update()
    .await?;
    laravel::db::query!("INSERT INTO sales (medic_user_id, medic_name, medic_jabatan, price, qty_bandage, qty_ifaks, qty_painkiller, created_at) VALUES (77, 'Synthetic Medic Legacy', 'Medic', 1250, 2, 2, 1, DATE_SUB(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 6 DAY))")
        .insert()
        .await?;
    Ok(())
}

async fn salary_count() -> laravel::Result<i64> {
    Ok(laravel::db::query!("SELECT COUNT(*) FROM salary")
        .scalar()
        .await?
        .unwrap_or_default())
}

async fn salary_aggregates() -> laravel::Result<Vec<(String, i64, i64, i64, i64)>> {
    #[derive(laravel::db::FromRow)]
    struct SalaryAggregate {
        unit_code: String,
        total_transaksi: i64,
        total_item: i64,
        total_rupiah: i64,
        bonus_40: i64,
    }

    let rows = laravel::db::query!(
        "SELECT unit_code, total_transaksi, total_item, total_rupiah, bonus_40 FROM salary ORDER BY unit_code"
    )
    .select_as::<SalaryAggregate>()
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.unit_code,
                row.total_transaksi,
                row.total_item,
                row.total_rupiah,
                row.bonus_40,
            )
        })
        .collect())
}

fn run_command(database_url: &str) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("salary:generate-weekly")
        .env("APP_ENV", "testing")
        .env("CACHE_STORE", "database")
        .env("DB_CONNECTION", "mysql")
        .env("DB_TIMEZONE", "+07:00")
        .env("DATABASE_URL", database_url)
        .output()
        .expect("Rust command should run")
}
