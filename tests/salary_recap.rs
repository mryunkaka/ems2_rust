use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn salary_test_app() -> Application {
    let database_url = std::env::var("EMS2_SALARY_RECAP_TEST_DATABASE_URL")
        .expect("EMS2_SALARY_RECAP_TEST_DATABASE_URL must target a synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && database_url.contains("@127.0.0.1:")
            && database_url.ends_with("/ems2_salary_recap_test"),
        "salary recap tests may only use loopback ems2_salary_recap_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user(id: i64, role: &str, unit: &str, all_units: bool, division: &str, position: &str) -> User {
    User {
        id,
        full_name: format!("Synthetic Salary User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: role.to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some(unit.to_owned()),
        can_view_all_units: Some(all_units),
        position: Some(position.to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS salary, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id BIGINT PRIMARY KEY, full_name VARCHAR(150) NOT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1) ENGINE=InnoDB")
        .update().await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, is_active) VALUES (91, 'Synthetic Payment Recipient', 1), (92, 'Synthetic Inactive Recipient', 0)")
        .insert().await?;
    laravel::db::query!(
        "CREATE TABLE salary (\
        id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,\
        medic_name VARCHAR(100) NOT NULL, medic_user_id BIGINT NULL, medic_jabatan VARCHAR(100) NULL,\
        unit_code VARCHAR(20) NULL, period_start DATE NOT NULL, period_end DATE NOT NULL,\
        total_transaksi INT NOT NULL DEFAULT 0, total_item INT NOT NULL DEFAULT 0,\
        total_rupiah BIGINT NOT NULL DEFAULT 0, bonus_40 BIGINT NOT NULL DEFAULT 0,\
        status VARCHAR(20) NOT NULL DEFAULT 'pending', paid_at DATETIME NULL, paid_by VARCHAR(100) NULL\
    ) ENGINE=InnoDB"
    )
    .update()
    .await?;
    laravel::db::query!("INSERT INTO salary (medic_name, medic_user_id, medic_jabatan, unit_code, period_start, period_end, total_transaksi, total_item, total_rupiah, bonus_40, status, paid_by, paid_at) VALUES \
        ('Synthetic Rox Medic', 11, 'Paramedic', 'roxwood', '2026-11-30', '2026-12-06', 2, 3, 5000, 2000, 'paid', 'Synthetic Manager', '2026-12-06 12:00:00'), \
        ('Synthetic Alta Medic', 12, 'Paramedic', 'alta', '2026-11-30', '2026-12-06', 1, 4, 3000, 1200, 'pending', NULL, NULL), \
        ('Synthetic Rox Medic', 11, 'Paramedic', 'roxwood', '2026-10-26', '2026-11-01', 1, 2, 1000, 400, 'pending', NULL, NULL), \
        ('Synthetic Other Medic', 33, 'Paramedic', 'roxwood', '2026-10-26', '2026-11-01', 1, 2, 1000, 400, 'pending', NULL, NULL)")
    .insert()
    .await?;
    Ok(())
}

#[laravel::test(app = salary_test_app)]
async fn salary_recap_enforces_unit_role_period_and_cache_scope(app: Application) -> laravel::Result<()> {
    fixtures().await?;

    app.get("/api/ui/salary?range=custom&from=2026-11-30&to=2026-12-06")
        .await
        .assert_redirect_contains("/login");

    let roxwood = app
        .get("/api/ui/salary?range=custom&from=2026-11-30&to=2026-12-06")
        .acting_as(&user(99, "Manager", "roxwood", false, "Management", "Manager"))
        .await;
    assert!(roxwood.header("cache-control").unwrap_or_default().contains("no-store"));
    let data = roxwood.assert_ok().json();
    assert_eq!(data["summary"]["totalMedics"], 1);
    assert_eq!(data["summary"]["totalTransactions"], 2);
    assert_eq!(data["summary"]["totalItems"], 3);
    assert_eq!(data["summary"]["totalRevenue"], 5000);
    assert_eq!(data["summary"]["totalBonus"], 2000);
    assert_eq!(data["summary"]["totalPaidBonus"], 2000);
    assert_eq!(data["summary"]["remainingBonus"], 0);
    assert_eq!(data["rows"].as_array().unwrap().len(), 1);
    assert!(!serde_json::to_string(&data).unwrap().contains("Synthetic Alta Medic"));

    let staff = app
        .get("/api/ui/salary?range=custom&from=2026-12-01&to=2026-12-01")
        .acting_as(&user(11, "Staff", "roxwood", false, "Medis", "Paramedic"))
        .await
        .assert_ok()
        .json();
    assert!(staff["summary"].is_null());
    let staff_rows = staff["rows"].as_array().unwrap();
    assert_eq!(staff_rows.len(), 2, "staff sees their own history across periods");
    assert!(staff_rows.iter().all(|row| row["medicUserId"] == 11));

    app.get("/api/ui/salary")
        .acting_as(&user(13, "Staff", "roxwood", false, "Medis", "Trainee"))
        .await
        .assert_status(403);

    app.get("/api/ui/salary?unit=alta")
        .acting_as(&user(14, "Manager", "roxwood", false, "Management", "Manager"))
        .await
        .assert_ok();

    let alta = app
        .get("/api/ui/salary?unit=alta&range=custom&from=2026-11-30&to=2026-12-06")
        .acting_as(&user(19, "Director", "roxwood", true, "Management", "Director"))
        .await
        .assert_ok()
        .json();
    assert_eq!(alta["unit"], "alta");
    assert_eq!(alta["rows"].as_array().unwrap().len(), 1);
    assert_eq!(alta["summary"]["totalRevenue"], 3000);

    app.get("/api/ui/salary")
        .acting_as(&user(15, "Staff", "alta", false, "Medis", "Paramedic"))
        .await
        .assert_redirect_contains("/dashboard");

    app.get("/api/ui/salary")
        .acting_as(&user(16, "Staff", "alta", true, "Medis", "Paramedic"))
        .await
        .assert_status(200);

    app.get("/dashboard/gaji.php")
        .acting_as(&user(17, "Manager", "roxwood", false, "Management", "Manager"))
        .await
        .assert_ok();

    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&user(20, "Manager", "roxwood", false, "Management", "Manager"))
        .header("sec-fetch-site", "cross-site")
        .json(serde_json::json!({"salary_id": 1, "pay_method": "direct"}))
        .await
        .assert_status(419);

    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&user(21, "Staff", "roxwood", false, "Medis", "Paramedic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"salary_id": 1, "pay_method": "direct"}))
        .await
        .assert_status(403);

    app.post("/api/ui/salary/payment")
        .acting_as(&user(24, "Manager", "roxwood", false, "Management", "Manager"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"salary_id": 3, "pay_method": "titip", "titip_to": 92}))
        .await
        .assert_status(422);

    let paid = app
        .post("/api/ui/salary/payment")
        .acting_as(&user(22, "Manager", "roxwood", false, "Management", "Manager"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"salary_id": 3, "pay_method": "direct"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(paid["success"], true);
    let direct_status: (String, String) = laravel::db::query!("SELECT status, paid_by FROM salary WHERE id = 3")
        .select_one_as()
        .await?
        .expect("direct payment row is present");
    assert_eq!(
        direct_status,
        ("paid".to_owned(), "Synthetic Salary User 22".to_owned())
    );

    let alta_paid = app
        .post("/dashboard/gaji_pay_process.php")
        .acting_as(&user(26, "Director", "roxwood", true, "Management", "Director"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"salary_id": 2, "pay_method": "direct", "unit": "alta"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(alta_paid["success"], true);
    let alta_paid_by: String = laravel::db::query!("SELECT paid_by FROM salary WHERE id = 2")
        .scalar()
        .await?
        .expect("Alta payment row is present");
    assert_eq!(alta_paid_by, "Synthetic Salary User 26");

    app.post("/dashboard/gaji_action.php")
        .acting_as(&user(23, "Director", "roxwood", false, "Management", "Director"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("id", "4"), ("pay_method", "titip"), ("titip_to", "91")])
        .await
        .assert_redirect_contains("/dashboard/gaji.php");
    let entrust_text: String = laravel::db::query!("SELECT paid_by FROM salary WHERE id = 4")
        .scalar()
        .await?
        .expect("entrusted payment row is present");
    assert_eq!(
        entrust_text,
        "Titip ke: Synthetic Payment Recipient (oleh Synthetic Salary User 23)"
    );

    app.post("/api/ui/salary/payment")
        .acting_as(&user(25, "Manager", "roxwood", false, "Management", "Manager"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"salary_id": 3, "pay_method": "direct"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test(app = salary_test_app)]
async fn salary_recap_validates_custom_dates_and_protects_legacy_page(app: Application) {
    app.get("/dashboard/gaji.php").await.assert_redirect_contains("/login");
    app.get("/api/ui/salary?range=custom&from=not-a-date&to=2026-12-01")
        .acting_as(&user(18, "Manager", "roxwood", false, "Management", "Manager"))
        .await
        .assert_status(422);
}
