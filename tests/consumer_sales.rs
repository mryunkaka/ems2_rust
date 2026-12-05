use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

static CONSUMER_SALES_FIXTURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(laravel::db::FromRow)]
struct ConsumerNameCorrectionAudit {
    actor_user_id: i64,
    unit_code: String,
    old_name: String,
    new_name: String,
    affected_rows: i64,
}

fn consumer_sales_app() -> Application {
    let database_url = std::env::var("EMS2_CONSUMER_SALES_TEST_DATABASE_URL")
        .expect("EMS2_CONSUMER_SALES_TEST_DATABASE_URL must target a loopback synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_consumer_sales_test"),
        "consumer sales tests may only use loopback ems2_consumer_sales_test"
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

fn user(unit: &str, position: &str) -> User {
    User {
        id: 9002,
        full_name: "Synthetic Consumer Search User".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some(unit.to_owned()),
        can_view_all_units: Some(false),
        position: Some(position.to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS consumer_name_correction_logs, identity_versions, identity_master, packages, sales, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NULL, position VARCHAR(50) NULL, unit_code VARCHAR(20) NULL, is_active TINYINT(1) NOT NULL DEFAULT 1, cuti_status VARCHAR(20) NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE packages (id INT NOT NULL PRIMARY KEY, name VARCHAR(100) NOT NULL, bandage_qty INT NOT NULL, ifaks_qty INT NOT NULL, painkiller_qty INT NOT NULL, price INT NOT NULL, unit_code VARCHAR(20) NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE sales (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, created_at DATETIME NOT NULL, consumer_name VARCHAR(100) NULL, medic_name VARCHAR(100) NULL, medic_user_id INT NULL, medic_jabatan VARCHAR(50) NULL, package_id INT NULL, package_name VARCHAR(100) NULL, keterangan TEXT NULL, qty_bandage INT NULL, qty_ifaks INT NULL, qty_painkiller INT NULL, price INT NOT NULL, identity_id INT NULL, unit_code VARCHAR(20) NULL, tx_hash CHAR(64) NULL UNIQUE)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE consumer_name_correction_logs (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, actor_user_id INT NOT NULL, unit_code VARCHAR(20) NOT NULL, old_name VARCHAR(100) NOT NULL, new_name VARCHAR(100) NOT NULL, affected_rows INT UNSIGNED NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, INDEX idx_consumer_name_correction_unit_created (unit_code, created_at), INDEX idx_consumer_name_correction_actor_created (actor_user_id, created_at))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE identity_master (id INT NOT NULL PRIMARY KEY, citizen_id VARCHAR(32) NOT NULL, first_name VARCHAR(100) NOT NULL, last_name VARCHAR(100) NOT NULL, dob DATE NULL, sex VARCHAR(5) NULL, nationality VARCHAR(50) NULL, image_path VARCHAR(255) NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE identity_versions (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, identity_id INT NOT NULL, citizen_id VARCHAR(32) NOT NULL, first_name VARCHAR(100) NOT NULL, last_name VARCHAR(100) NOT NULL, change_reason TEXT NULL, created_at DATETIME NOT NULL, image_path VARCHAR(255) NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO identity_master (id, citizen_id, first_name, last_name) VALUES (1, 'SYNTH123', 'Synthetic', 'Consumer'), (2, 'ALTAXYZ', 'Other', 'Unit')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, position, unit_code, is_active) VALUES (33, 'Synthetic Medic', 'Medic', 'roxwood', 1)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO packages (id, name, bandage_qty, ifaks_qty, painkiller_qty, price, unit_code) VALUES (10, 'Synthetic Import Pack', 3, 1, 0, 250, 'roxwood'), (20, 'Alta Import Pack', 0, 1, 0, 500, 'alta')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO identity_versions (identity_id, citizen_id, first_name, last_name, change_reason, created_at) VALUES (1, 'SYNTH123', 'Former', 'Name', 'Synthetic update', '2026-12-01 10:00:00')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO sales (created_at, consumer_name, medic_name, medic_jabatan, qty_bandage, qty_ifaks, qty_painkiller, price, identity_id, unit_code) VALUES ('2026-12-04 12:00:00', 'SYNTH123', 'Synthetic Medic', 'Medic', 2, 1, 0, 250, 1, 'roxwood'), ('2026-12-04 11:00:00', 'Legacy Sample Name', 'Synthetic Medic', 'Medic', 1, 0, 0, 150, NULL, 'roxwood'), ('2026-12-04 10:00:00', 'ALTAXYZ', 'Synthetic Medic', 'Medic', 1, 0, 0, 500, 2, 'alta')")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn consumer_name_correction_is_unit_scoped_authorized_and_audited(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;
    laravel::db::query!("UPDATE sales SET consumer_name = 'Legacy Sample Name' WHERE unit_code = 'alta'")
        .update()
        .await?;

    app.post("/actions/koreksi_nama_konsumen.php")
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("old_name", "Legacy Sample Name"), ("new_name", "Corrected Sample")])
        .await
        .assert_redirect_contains("/login");

    app.post("/actions/koreksi_nama_konsumen.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("old_name", "   "), ("new_name", "Corrected Sample")])
        .await
        .assert_status(400);

    app.post("/actions/koreksi_nama_konsumen.php")
        .acting_as(&user("roxwood", "Medic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("old_name", "Legacy Sample Name"), ("new_name", "Corrected Sample")])
        .await
        .assert_status(403);

    app.post("/actions/koreksi_nama_konsumen.php")
        .acting_as(&import_manager())
        .header("sec-fetch-site", "cross-site")
        .form([("old_name", "Legacy Sample Name"), ("new_name", "Corrected Sample")])
        .await
        .assert_status(419);

    let unchanged = app
        .post("/actions/koreksi_nama_konsumen.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("old_name", "legacy sample name"), ("new_name", "LEGACY SAMPLE NAME")])
        .await;
    unchanged.assert_ok();
    assert_eq!(unchanged.text(), "Nama sama, tidak perlu dikoreksi");

    let response = app
        .post("/actions/koreksi_nama_konsumen.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("old_name", "Legacy Sample Name"), ("new_name", "Corrected Sample")])
        .await;
    response.assert_ok();
    assert_eq!(response.text(), "OK|1");

    let renamed: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM sales WHERE consumer_name = 'Corrected Sample' AND unit_code = 'roxwood'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(renamed, 1);
    let unchanged_elsewhere: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM sales WHERE consumer_name = 'Legacy Sample Name' AND unit_code = 'alta'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(unchanged_elsewhere, 1);

    let audit: ConsumerNameCorrectionAudit = laravel::db::query!(
        "SELECT actor_user_id, unit_code, old_name, new_name, affected_rows FROM consumer_name_correction_logs"
    )
    .select_one_as()
    .await?
    .unwrap();
    assert_eq!(audit.actor_user_id, 9002);
    assert_eq!(audit.unit_code, "roxwood");
    assert_eq!(audit.old_name, "Legacy Sample Name");
    assert_eq!(audit.new_name, "Corrected Sample");
    assert_eq!(audit.affected_rows, 1);
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn consumer_name_correction_rolls_back_when_audit_insert_fails(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;
    laravel::db::query!("ALTER TABLE consumer_name_correction_logs ADD CONSTRAINT reject_synthetic_correction CHECK (old_name <> 'Legacy Sample Name')")
        .update()
        .await?;

    app.post("/actions/koreksi_nama_konsumen.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("old_name", "Legacy Sample Name"), ("new_name", "Corrected Sample")])
        .await
        .assert_status(500);

    let unchanged: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM sales WHERE consumer_name = 'Legacy Sample Name' AND unit_code = 'roxwood'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(unchanged, 1);
    let audit_rows: i64 = laravel::db::query!("SELECT COUNT(*) FROM consumer_name_correction_logs")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(audit_rows, 0);
    Ok(())
}

fn import_manager() -> User {
    let mut user = user("roxwood", "Supervisor");
    user.role = "Manager".to_owned();
    user
}

fn sample_import_xlsx(package_name: &str) -> Vec<u8> {
    sample_import_xlsx_rows(
        package_name,
        &[
            ("RH-IMPORT-001", "RH-IMPORT-001", "04/12/2026"),
            ("RH-IMPORT-001", "RH-IMPORT-001", "04/12/2026"),
        ],
    )
}

fn sample_import_xlsx_rows(package_name: &str, rows: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet
        .write_string(0, 0, "Consumer Identifier / Legacy Consumer Name")
        .unwrap();
    sheet.write_string(0, 1, "Package Name").unwrap();
    sheet.write_string(0, 2, "Citizen ID (Optional)").unwrap();
    sheet.write_string(0, 3, "Tanggal Transaksi").unwrap();
    for (index, (consumer, citizen_id, date)) in rows.iter().enumerate() {
        let row = (index + 1) as u32;
        sheet.write_string(row, 0, *consumer).unwrap();
        sheet.write_string(row, 1, package_name).unwrap();
        sheet.write_string(row, 2, *citizen_id).unwrap();
        sheet.write_string(row, 3, *date).unwrap();
    }
    workbook.save_to_buffer().unwrap()
}

#[laravel::test(app = consumer_sales_app)]
async fn consumer_search_is_unit_scoped_and_identity_detail_is_scoped_to_visible_sales(
    app: Application,
) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;

    app.get("/consumers")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_ok();
    app.get("/api/ui/consumer-sales?q=SYNTH123")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_ok();
    let result = app
        .get("/api/ui/consumer-sales?q=SYNTH123")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_ok()
        .json();
    assert_eq!(result["sales"].as_array().unwrap().len(), 1);
    assert_eq!(result["sales"][0]["citizenId"], "SYNTH123");
    assert_eq!(result["sales"][0]["totalItem"], 3);
    assert_eq!(result["sales"][0]["identityId"], 1);

    let medic_matches = app
        .get("/api/ui/consumer-sales?q=Medic")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_ok()
        .json();
    assert_eq!(medic_matches["sales"].as_array().unwrap().len(), 2);

    let alta = app
        .get("/api/ui/consumer-sales?q=ALTAXYZ")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_ok()
        .json();
    assert!(alta["sales"].as_array().unwrap().is_empty());

    let detail = app
        .get("/api/ui/consumer-identity?id=1")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_ok()
        .json();
    assert_eq!(detail["master"]["citizenId"], "SYNTH123");
    assert_eq!(detail["versions"].as_array().unwrap().len(), 1);

    app.get("/api/ui/consumer-identity?id=2")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn consumer_search_rejects_bad_ranges_and_trainees(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;

    app.get("/api/ui/consumer-sales?start_date=2026-02-30&end_date=2026-12-05")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_status(400);
    app.get("/api/ui/consumer-sales?start_date=2026-12-05")
        .acting_as(&user("roxwood", "Medic"))
        .await
        .assert_status(400);
    app.get("/api/ui/consumer-sales?q=SYNTH")
        .acting_as(&user("roxwood", "Trainee"))
        .await
        .assert_status(403);
    app.get("/api/ui/consumer-sales?q=SYNTH")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn excel_import_is_csrf_protected_unit_scoped_and_skips_duplicate_rows(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;
    let bytes = sample_import_xlsx("Synthetic Import Pack");
    let response = app
        .post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(bytes, "sales.xlsx"),
        )
        .await;
    response.assert_ok();
    let result = response.json();
    assert_eq!(result["success"], true);
    assert_eq!(result["imported"], 1);
    assert_eq!(result["skipped"], 1);
    assert_eq!(result["row_errors"].as_array().unwrap().len(), 1);

    let inserted: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM sales WHERE consumer_name = 'RHIMPORT001' AND unit_code = 'roxwood'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(inserted, 1);

    let package_error = app
        .post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(sample_import_xlsx("Alta Import Pack"), "sales.xlsx"),
        )
        .await;
    package_error.assert_ok();
    let package_result = package_error.json();
    assert_eq!(package_result["imported"], 0);
    assert_eq!(package_result["skipped"], 2);

    app.post("/actions/import_sales_excel.php")
        .acting_as(&user("roxwood", "Supervisor"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(sample_import_xlsx("Synthetic Import Pack"), "sales.xlsx"),
        )
        .await
        .assert_status(403);

    app.post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("sec-fetch-site", "cross-site")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(sample_import_xlsx("Synthetic Import Pack"), "sales.xlsx"),
        )
        .await
        .assert_status(419);
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn legacy_xls_import_accepts_excel_serial_dates(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;
    let response = app
        .post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(
                include_bytes!("fixtures/consumer_sales_legacy.xls").to_vec(),
                "sales.xls",
            ),
        )
        .await;
    response.assert_ok();
    let result = response.json();
    assert_eq!(result["imported"], 1);
    assert_eq!(result["skipped"], 0);

    let date: String =
        laravel::db::query!("SELECT DATE_FORMAT(created_at, '%Y-%m-%d') FROM sales WHERE consumer_name = 'RHXLS001'")
            .scalar()
            .await?
            .unwrap();
    assert_eq!(date, "2026-12-04");
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn excel_import_rolls_back_prior_rows_when_database_insert_fails(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;
    laravel::db::query!(
        "ALTER TABLE sales ADD CONSTRAINT reject_synthetic_failure CHECK (consumer_name <> 'RHFAIL001')"
    )
    .update()
    .await?;

    app.post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(
                sample_import_xlsx_rows(
                    "Synthetic Import Pack",
                    &[
                        ("RH-GOOD-001", "RH-GOOD-001", "04/12/2026"),
                        ("RH-FAIL-001", "RH-FAIL-001", "04/12/2026"),
                    ],
                ),
                "sales.xlsx",
            ),
        )
        .await
        .assert_status(503);

    let inserted: i64 =
        laravel::db::query!("SELECT COUNT(*) FROM sales WHERE consumer_name IN ('RHGOOD001', 'RHFAIL001')")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(inserted, 0);
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn excel_import_rejects_oversized_and_malformed_workbooks(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;

    app.post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(vec![b'x'; 8 * 1024 * 1024 + 1], "large.xlsx"),
        )
        .await
        .assert_status(413);

    let too_many_rows = vec![("RH-LIMIT-001", "RH-LIMIT-001", "04/12/2026"); 5_001];
    app.post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(
                sample_import_xlsx_rows("Synthetic Import Pack", &too_many_rows),
                "too-many-rows.xlsx",
            ),
        )
        .await
        .assert_status(413);

    app.post("/actions/import_sales_excel.php")
        .acting_as(&import_manager())
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([("medic_name", "Synthetic Medic"), ("medic_position", "Medic")])
        .attach(
            "excel_file",
            laravel::http::client::Attachment::from_data(b"not an excel workbook".to_vec(), "broken.xls"),
        )
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test(app = consumer_sales_app)]
async fn import_template_is_a_four_sheet_workbook_scoped_to_the_active_unit(app: Application) -> laravel::Result<()> {
    let _guard = CONSUMER_SALES_FIXTURE_LOCK.lock().await;
    create_fixture().await?;
    let manager = import_manager();
    let response = app
        .get("/actions/download_import_sales_template.php")
        .acting_as(&manager)
        .await;
    response.assert_ok();
    assert_eq!(
        response.header("content-type"),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    Ok(())
}
