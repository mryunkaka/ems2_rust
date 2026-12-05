use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn preview_app() -> Application {
    let database_url = std::env::var("EMS2_MEDICAL_SERVICE_PREVIEW_TEST_DATABASE_URL")
        .expect("EMS2_MEDICAL_SERVICE_PREVIEW_TEST_DATABASE_URL must use a loopback synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_medical_service_preview_test"),
        "medical service preview tests may only use loopback ems2_medical_service_preview_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user() -> User {
    User {
        id: 9301,
        full_name: "Synthetic Medical Service User".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS ems_sales").update().await?;
    laravel::db::query!("DROP TABLE IF EXISTS medical_regulations")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE ems_sales (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, service_type VARCHAR(50) NOT NULL, service_detail VARCHAR(100) NOT NULL, operasi_tingkat VARCHAR(10) NULL, medicine_usage TEXT NULL, patient_name VARCHAR(100) NULL, location VARCHAR(10) NULL, qty INT NULL DEFAULT 1, price INT NOT NULL DEFAULT 0, total INT NOT NULL DEFAULT 0, payment_type VARCHAR(20) NULL, medic_name VARCHAR(100) NOT NULL, medic_jabatan VARCHAR(100) NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, unit_code VARCHAR(20) NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE medical_regulations (code VARCHAR(50) NOT NULL PRIMARY KEY, price_type VARCHAR(20) NOT NULL, price_min INT NOT NULL, price_max INT NOT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO medical_regulations (code, price_type, price_min, price_max, is_active) VALUES ('PP_RS', 'FIXED', 100, 100, 1), ('PP_PALETO', 'FIXED', 110, 110, 1), ('PP_GUNUNG', 'FIXED', 120, 120, 1), ('PP_PERANG', 'FIXED', 130, 130, 1), ('PP_UFC', 'FIXED', 140, 140, 1), ('TR_RS', 'FIXED', 160, 160, 1), ('TR_LUAR', 'FIXED', 150, 150, 1), ('SK_KES', 'FIXED', 25, 25, 1), ('SK_PSI', 'FIXED', 30, 30, 1), ('BLEEDING_PELURU', 'FIXED', 15, 15, 1), ('BLEEDING_OBAT', 'FIXED', 10, 10, 1), ('OP_BESAR', 'RANGE', 10, 40, 1), ('OP_KECIL', 'RANGE', 100, 130, 1), ('RI_REG', 'FIXED', 80, 80, 1), ('RI_VIP', 'FIXED', 90, 90, 1), ('PEMAKAMAN', 'FIXED', 55, 55, 1), ('KREMASI', 'FIXED', 50, 50, 1)")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = preview_app)]
async fn preview_matches_legacy_price_rules_and_protects_the_post_route(app: Application) -> laravel::Result<()> {
    create_fixture().await?;
    let actor = user();

    app.get("/medical-services/preview").acting_as(&actor).await.assert_ok();
    app.get("/medical-services/preview")
        .await
        .assert_redirect_contains("/login");

    let pingsan_response = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("service_type", "Pingsan"),
            ("service_detail", "RS"),
            ("is_gunshot", "1"),
            ("meds[]", "bandage"),
            ("meds[]", "ifaks"),
        ])
        .await;
    pingsan_response.assert_ok();
    assert_eq!(
        pingsan_response.header("cache-control"),
        Some("private, no-store, max-age=0")
    );
    let pingsan = pingsan_response.json();
    assert_eq!(pingsan["total"], 130);
    assert_eq!(pingsan["breakdown"]["base_price"], 100);
    assert_eq!(pingsan["breakdown"]["medicine"]["count"], 2);
    assert_eq!(pingsan["breakdown"]["medicine"]["per_item"], 15);
    assert_eq!(pingsan["breakdown"]["medicine"]["type"], "PELURU");
    assert_eq!(pingsan["breakdown"]["medicine"]["subtotal"], 30);

    let operation = app
        .post("/api/medical-services/price-preview")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("service_type", "Operasi"),
            ("service_detail", "Besar"),
            ("operasi_tingkat", "Sedang"),
        ])
        .await
        .assert_ok()
        .json();
    let operation_price = operation["total"].as_i64().unwrap();
    assert!((21..=30).contains(&operation_price));

    let treatment = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("service_type", "Treatment"), ("service_detail", "RS")])
        .await
        .assert_ok()
        .json();
    assert_eq!(treatment["total"], 160);
    assert_eq!(treatment["breakdown"]["medicine"]["per_item"], 10);

    let letter = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("service_type", "Surat"), ("service_detail", "Psychology")])
        .await
        .assert_ok()
        .json();
    assert_eq!(letter["total"], 30);

    let death = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("service_type", "Kematian"), ("service_detail", "Kremasi")])
        .await
        .assert_ok()
        .json();
    assert_eq!(death["total"], 50);

    let plastic = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("service_type", "Plastik"), ("service_detail", "Operasi Plastik")])
        .await
        .assert_ok()
        .json();
    assert_eq!(plastic["total"], 20_280);

    let unknown = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("service_type", "Unknown")])
        .await
        .assert_ok()
        .json();
    assert_eq!(unknown["success"], true);
    assert_eq!(unknown["total"], 0);

    app.post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("service_type", "Operasi"),
            ("service_detail", "Besar"),
            ("operasi_tingkat", "Impossible"),
        ])
        .await
        .assert_status(422);

    let inpatient = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("service_type", "Rawat Inap"),
            ("service_detail", "Reguler"),
            ("qty", "4"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(inpatient["total"], 320);
    assert_eq!(inpatient["breakdown"]["base_price"], 0);

    let stored_service = app
        .post("/api/medical-services")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({
            "service_type": "Pingsan",
            "service_detail": "RS",
            "is_gunshot": "1",
            "meds": ["Head", "Left Arm"],
            "price": 1,
            "total": 1
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(stored_service["success"], true);
    assert_eq!(stored_service["total"], 130);
    let stored_count = laravel::db::query!("SELECT COUNT(*) AS count FROM ems_sales")
        .select_one_as::<SalesCount>()
        .await?
        .expect("synthetic medical service row must be stored");
    assert_eq!(stored_count.count, 1);

    let stored_operation = app
        .post("/dashboard/ems_services.php")
        .acting_as(&actor)
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("service_type", "Operasi"),
            ("service_detail", "Besar"),
            ("operasi_tingkat", "Sedang"),
            ("dpjp_name", "Synthetic DPJP"),
            ("team_names[]", "Synthetic Team"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(stored_operation["success"], true);
    let stored_count = laravel::db::query!("SELECT COUNT(*) AS count FROM ems_sales")
        .select_one_as::<SalesCount>()
        .await?
        .expect("operation shares must be stored in one transaction");
    assert_eq!(stored_count.count, 4);

    let summary_response = app.get("/api/ui/medical-services?range=today").acting_as(&actor).await;
    summary_response.assert_ok();
    assert_eq!(
        summary_response.header("cache-control"),
        Some("private, no-store, max-age=0")
    );
    let summary = summary_response.json();
    assert_eq!(summary["recap"]["record_count"], 1);
    assert_eq!(summary["recap"]["cash"], 130);
    assert_eq!(summary["recap"]["total"], 130);
    assert_eq!(summary["recap"]["p3k"], 1);
    assert_eq!(summary["recap"]["gauze"], 1);
    assert_eq!(summary["recap"]["iodine"], 1);
    assert_eq!(summary["sales"][0]["serviceType"], "Pingsan");

    app.get("/api/ui/medical-services?range=custom&from=2026-02-31&to=2026-03-01")
        .acting_as(&actor)
        .await
        .assert_status(422);
    app.get("/api/ui/medical-services?range=custom&from=2026-03-02&to=2026-03-01")
        .acting_as(&actor)
        .await
        .assert_status(422);
    app.get("/api/ui/medical-services")
        .await
        .assert_redirect_contains("/login");

    app.post("/ajax/ems_preview_price.php")
        .acting_as(&actor)
        .header("sec-fetch-site", "cross-site")
        .header("x-csrf-token", "invalid-csrf-token")
        .form([("service_type", "Surat"), ("service_detail", "Kesehatan")])
        .await
        .assert_status(419);
    app.post("/ajax/ems_preview_price.php")
        .form([("service_type", "Surat"), ("service_detail", "Kesehatan")])
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

#[derive(laravel::db::FromRow)]
struct SalesCount {
    count: i64,
}
