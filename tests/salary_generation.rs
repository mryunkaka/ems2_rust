use app::models::User;
use laravel::cache;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn generation_app() -> Application {
    let database_url = std::env::var("EMS2_SALARY_GENERATION_TEST_DATABASE_URL")
        .expect("EMS2_SALARY_GENERATION_TEST_DATABASE_URL must target synthetic MySQL");
    assert!(
        database_url.starts_with("mysql://")
            && database_url.contains("@127.0.0.1:")
            && database_url.ends_with("/ems2_salary_generation_test"),
        "salary generation tests may only use loopback ems2_salary_generation_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("CACHE_STORE", "database".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DB_TIMEZONE", "+07:00".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user(id: i64, role: &str, all_units: bool) -> User {
    User {
        id,
        full_name: format!("Synthetic Payroll Manager {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: role.to_owned(),
        division: Some("Management".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(all_units),
        position: Some("Director".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS cache_locks, salary, sales")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE cache_locks (`key` VARCHAR(255) NOT NULL PRIMARY KEY, owner VARCHAR(255) NOT NULL, expiration DATETIME(6) NOT NULL, KEY cache_locks_expiration_index (expiration)) ENGINE=InnoDB")
        .update().await?;
    laravel::db::query!("CREATE TABLE sales (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id BIGINT NULL, medic_name VARCHAR(100) NOT NULL, medic_jabatan VARCHAR(100) NOT NULL, unit_code VARCHAR(20) NULL, price BIGINT NOT NULL, qty_bandage INT NOT NULL DEFAULT 0, qty_ifaks INT NOT NULL DEFAULT 0, qty_painkiller INT NOT NULL DEFAULT 0, created_at DATETIME NOT NULL) ENGINE=InnoDB")
        .update().await?;
    laravel::db::query!("CREATE TABLE salary (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id BIGINT NULL, medic_name VARCHAR(100) NOT NULL, medic_jabatan VARCHAR(100) NULL, unit_code VARCHAR(20) NULL, period_start DATE NOT NULL, period_end DATE NOT NULL, total_transaksi INT NOT NULL DEFAULT 0, total_item INT NOT NULL DEFAULT 0, total_rupiah BIGINT NOT NULL DEFAULT 0, bonus_40 BIGINT NOT NULL DEFAULT 0, status VARCHAR(20) NOT NULL DEFAULT 'pending', paid_at DATETIME NULL, paid_by VARCHAR(150) NULL, UNIQUE KEY uniq_salary (medic_name, period_start, period_end, unit_code)) ENGINE=InnoDB")
        .update().await?;
    laravel::db::query!("INSERT INTO sales (medic_user_id, medic_name, medic_jabatan, unit_code, price, qty_bandage, qty_ifaks, qty_painkiller, created_at) VALUES \
        (31, 'Synthetic Roxwood Medic', 'Paramedic', 'roxwood', 2001, 2, 1, 0, DATE_SUB(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 6 DAY)), \
        (32, 'Synthetic Alta Medic', 'Paramedic', 'alta', 3000, 2, 1, 1, DATE_SUB(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 6 DAY))")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = generation_app)]
async fn manual_generation_is_role_unit_lock_and_idempotency_scoped(app: Application) -> laravel::Result<()> {
    fixtures().await?;

    app.post("/api/ui/salary/generate")
        .await
        .assert_redirect_contains("/login");
    app.post("/api/ui/salary/generate")
        .acting_as(&user(41, "Staff", false))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"unit": "alta"}))
        .await
        .assert_status(403);
    app.post("/api/ui/salary/generate")
        .acting_as(&user(42, "Manager", false))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"unit": "alta"}))
        .await
        .assert_status(403);
    app.post("/api/ui/salary/generate")
        .acting_as(&user(43, "Director", true))
        .header("sec-fetch-site", "cross-site")
        .json(serde_json::json!({"unit": "alta"}))
        .await
        .assert_status(419);

    let alta = app
        .post("/api/ui/salary/generate")
        .acting_as(&user(44, "Vice Director", true))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"unit": "alta"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(alta["success"], true);
    assert_eq!(alta["periodsCreated"], 1);
    assert_eq!(alta["salaryRowsCreated"], 1);
    let alta_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM salary WHERE unit_code = 'alta'")
        .scalar()
        .await?
        .unwrap_or_default();
    let roxwood_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM salary WHERE unit_code = 'roxwood'")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!((alta_count, roxwood_count), (1, 0));
    let amount: (i64, i64, i64, i64) = laravel::db::query!(
        "SELECT total_transaksi, total_item, total_rupiah, bonus_40 FROM salary WHERE unit_code = 'alta'"
    )
    .select_one_as()
    .await?
    .expect("Alta row generated");
    assert_eq!(amount, (1, 4, 3000, 1200));

    let duplicate = app
        .post("/api/ui/salary/generate")
        .acting_as(&user(45, "Director", true))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"unit": "alta"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(duplicate["periodsCreated"], 0);
    assert_eq!(duplicate["periodsSkippedExisting"], 1);
    assert_eq!(salary_count().await?, 1);

    let lock = cache::lock("ems2:salary-generate-weekly", 10.minutes())?;
    assert!(lock.acquire().await?);
    app.post("/dashboard/gaji_generate_manual.php")
        .acting_as(&user(46, "Director", true))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("unit", "roxwood")])
        .await
        .assert_redirect_contains("/dashboard/gaji.php?msg=busy");
    lock.release().await?;

    let legacy = app
        .post("/dashboard/gaji_generate_manual.php")
        .acting_as(&user(47, "Director", true))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("unit", "roxwood")])
        .await;
    legacy.assert_redirect_contains("/dashboard/gaji.php?generated=1");
    let unit_count: i64 = laravel::db::query!("SELECT COUNT(DISTINCT unit_code) FROM salary")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(unit_count, 2);
    Ok(())
}

async fn salary_count() -> laravel::Result<i64> {
    Ok(laravel::db::query!("SELECT COUNT(*) FROM salary")
        .scalar()
        .await?
        .unwrap_or_default())
}
