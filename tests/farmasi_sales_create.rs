use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

static FARMASI_FIXTURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn farmasi_test_app() -> Application {
    let database_url = std::env::var("FARMASI_TEST_DATABASE_URL")
        .expect("FARMASI_TEST_DATABASE_URL must point to the isolated synthetic farmasi test database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_farmasi_test"),
        "farmasi fixtures may only use the loopback ems2_farmasi_test database"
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

fn user() -> app::models::User {
    user_with_division("Medis")
}

fn user_with_division(division: &str) -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Pharmacy Staff".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_sales_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS consumer_blacklist, farmasi_activities, user_farmasi_sessions, user_farmasi_status, farmasi_online_settings, sales, packages, user_rh")
        .update()
        .await?;
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NOT NULL, position VARCHAR(100) NULL, tanggal_masuk DATE NULL, citizen_id VARCHAR(30) NULL, batch INT NULL, unit_code VARCHAR(20) NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE packages (id INT NOT NULL PRIMARY KEY, name VARCHAR(100) NOT NULL, price INT NOT NULL, bandage_qty INT NOT NULL DEFAULT 0, ifaks_qty INT NOT NULL DEFAULT 0, painkiller_qty INT NOT NULL DEFAULT 0, unit_code VARCHAR(20) NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE sales (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, consumer_name VARCHAR(100) NOT NULL, medic_name VARCHAR(100) NOT NULL, medic_user_id INT NULL, medic_jabatan VARCHAR(50) NOT NULL, unit_code VARCHAR(20) NULL, package_id INT NOT NULL, package_name VARCHAR(100) NOT NULL, price INT NOT NULL, qty_bandage INT NOT NULL DEFAULT 0, qty_ifaks INT NOT NULL DEFAULT 0, qty_painkiller INT NOT NULL DEFAULT 0, keterangan TEXT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, tx_hash CHAR(64) NOT NULL UNIQUE)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE farmasi_online_settings (id INT NOT NULL PRIMARY KEY, max_online_medics INT NULL DEFAULT 0, cooldown_minutes INT NULL DEFAULT 0)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE user_farmasi_status (user_id INT NOT NULL PRIMARY KEY, status VARCHAR(20) NOT NULL, last_activity_at DATETIME NULL, last_confirm_at DATETIME NULL, auto_offline_at DATETIME NULL, updated_at DATETIME NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE user_farmasi_sessions (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, medic_name VARCHAR(100) NOT NULL, medic_jabatan VARCHAR(50) NOT NULL, session_start DATETIME NOT NULL, session_end DATETIME NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE farmasi_activities (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, activity_type VARCHAR(40) NOT NULL, medic_user_id INT NOT NULL, medic_name VARCHAR(100) NOT NULL, description VARCHAR(255) NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, position, tanggal_masuk, citizen_id, batch, unit_code, is_active) VALUES (42, 'Synthetic Pharmacy Staff', 'Medic', '2020-01-01', 'STAFF-TEST-42', 1, 'roxwood', 1), (43, 'Synthetic Manual Medic', 'specialist', '2020-01-01', 'STAFF-TEST-43', 1, 'roxwood', 1), (44, 'Synthetic Alta Medic', 'specialist', '2020-01-01', 'STAFF-TEST-44', 1, 'alta', 1)"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "INSERT INTO packages (id, name, price, bandage_qty, ifaks_qty, painkiller_qty, unit_code) VALUES (101, 'Paket Synthetic A', 1000, 5, 0, 0, 'roxwood'), (102, 'Paket Synthetic B', 2000, 0, 2, 0, 'roxwood'), (201, 'Paket Alta', 3000, 0, 0, 1, 'alta')"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "INSERT INTO farmasi_online_settings (id, max_online_medics, cooldown_minutes) VALUES (1, 0, 0)"
    )
    .insert()
    .await?;
    Ok(())
}

#[derive(laravel::db::FromRow)]
struct SaleQuantities {
    bandage: i64,
    ifaks: i64,
    painkiller: i64,
}

#[laravel::test(app = farmasi_test_app)]
async fn stores_selected_packages_atomically_and_activates_the_medic(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;

    let form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    form.assert_ok();
    let token = form.json()["txToken"].as_str().unwrap().to_owned();
    assert_eq!(form.json()["profileComplete"], true);
    assert_eq!(form.json()["packages"].as_array().unwrap().len(), 2);

    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&form)
        .form([
            ("tx_token", token.as_str()),
            ("consumer_name", "abc-123xyz"),
            ("package_ids[]", "101"),
            ("package_ids[]", "102"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");

    let sale_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(sale_count, 2);
    let quantities = laravel::db::query!(
        "SELECT SUM(qty_bandage) AS bandage, SUM(qty_ifaks) AS ifaks, SUM(qty_painkiller) AS painkiller FROM sales WHERE consumer_name = 'ABC123XYZ'"
    )
    .select_one_as::<SaleQuantities>()
    .await?;
    let quantities = quantities.expect("synthetic sales aggregation row exists");
    assert_eq!((quantities.bandage, quantities.ifaks, quantities.painkiller), (5, 2, 0));
    let status: String = laravel::db::query!("SELECT status FROM user_farmasi_status WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(status, "online");
    let sessions: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_farmasi_sessions WHERE user_id = 42 AND session_end IS NULL"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(sessions, 1);

    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn rejects_a_repeated_daily_citizen_id_without_partial_sale_rows(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;
    laravel::db::query!(
        "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name, price, qty_bandage, created_at, tx_hash) VALUES ('ABC123XYZ', 'Another Synthetic Medic', 43, 'Medic', 'roxwood', 101, 'Paket Synthetic A', 1000, 5, NOW(), REPEAT('a', 64))"
    )
    .insert()
    .await?;

    let form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    form.assert_ok();
    let token = form.json()["txToken"].as_str().unwrap().to_owned();
    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&form)
        .form([
            ("tx_token", token.as_str()),
            ("consumer_name", "ABC123XYZ"),
            ("package_ids[]", "102"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");

    let sale_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(sale_count, 1);
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn manual_sales_are_division_unit_and_duplicate_scoped(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;

    let operator = user_with_division("General Affair");
    let form = app.get("/api/ui/pharmacy-sales-form").acting_as(&operator).await;
    form.assert_ok();
    assert_eq!(form.json()["manualEntryAllowed"], true);
    let token = form.json()["manualTxToken"].as_str().unwrap().to_owned();
    let sale = serde_json::json!({
        "tx_token": token,
        "transaction_date": "2026-01-02",
        "consumer_name": "abc-123xyz",
        "medic_user_id": 43,
        "medic_name": "Synthetic Manual Medic",
        "package_ids": [101, 102],
        "custom_package": true,
    });
    let saved = app
        .post("/api/pharmacy/manual-sales")
        .acting_as(&operator)
        .with_cookies_from(&form)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(sale.clone())
        .await;
    saved.assert_ok();
    assert_eq!(saved.json()["success"], true);
    assert_eq!(saved.json()["manualTxToken"].as_str().unwrap().len(), 64);
    let replay = app
        .post("/api/pharmacy/manual-sales")
        .acting_as(&operator)
        .with_cookies_from(&saved)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(sale.clone())
        .await;
    replay.assert_status(419);

    #[derive(laravel::db::FromRow)]
    struct SavedManualSale {
        consumer_name: String,
        medic_name: String,
        medic_user_id: i64,
        medic_jabatan: String,
        unit_code: String,
        package_id: i64,
        package_name: String,
        price: i64,
        qty_bandage: i32,
        qty_ifaks: i32,
        keterangan: Option<String>,
        tx_hash: String,
    }
    let stored = laravel::db::query!("SELECT consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name, price, qty_bandage, qty_ifaks, keterangan, tx_hash FROM sales")
        .select_one_as::<SavedManualSale>().await?.expect("manual sale row was inserted");
    assert_eq!(stored.consumer_name, "ABC123XYZ");
    assert_eq!(stored.medic_name, "Synthetic Manual Medic");
    assert_eq!(stored.medic_user_id, 43);
    assert_eq!(stored.medic_jabatan, "Dokter Spesialis");
    assert_eq!(stored.unit_code, "roxwood");
    assert_eq!(stored.package_id, 101);
    assert_eq!(stored.package_name, "Paket Custom");
    assert_eq!(stored.price, 3000);
    assert_eq!((stored.qty_bandage, stored.qty_ifaks), (5, 2));
    assert!(
        stored
            .keterangan
            .as_deref()
            .unwrap()
            .contains("Synthetic Pharmacy Staff")
    );
    assert_eq!(stored.tx_hash.len(), 64);

    let next_form = app.get("/api/ui/pharmacy-sales-form").acting_as(&operator).await;
    let next_token = next_form.json()["manualTxToken"].as_str().unwrap().to_owned();
    let duplicate = app
        .post("/api/pharmacy/manual-sales")
        .acting_as(&operator)
        .with_cookies_from(&next_form)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({
            "tx_token": next_token,
            "transaction_date": "2026-01-02",
            "consumer_name": "ABC123XYZ",
            "medic_user_id": 43,
            "medic_name": "Synthetic Manual Medic",
            "package_ids": [101],
            "custom_package": false,
        }))
        .await;
    duplicate.assert_status(409);

    let alta_form = app.get("/api/ui/pharmacy-sales-form").acting_as(&operator).await;
    let alta_token = alta_form.json()["manualTxToken"].as_str().unwrap().to_owned();
    let wrong_unit = app
        .post("/api/pharmacy/manual-sales")
        .acting_as(&operator)
        .with_cookies_from(&alta_form)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({
            "tx_token": alta_token,
            "transaction_date": "2026-01-03",
            "consumer_name": "other-123xyz",
            "medic_user_id": 44,
            "medic_name": "Synthetic Alta Medic",
            "package_ids": [201],
            "custom_package": false,
        }))
        .await;
    wrong_unit.assert_status(422);

    let standard_form = app.get("/api/ui/pharmacy-sales-form").acting_as(&operator).await;
    let standard_token = standard_form.json()["manualTxToken"].as_str().unwrap().to_owned();
    let standard = app
        .post("/api/pharmacy/manual-sales")
        .acting_as(&operator)
        .with_cookies_from(&standard_form)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({
            "tx_token": standard_token,
            "transaction_date": "2026-01-04",
            "consumer_name": "single-123xyz",
            "medic_user_id": 43,
            "medic_name": "Synthetic Manual Medic",
            "package_ids": [101],
            "custom_package": false,
        }))
        .await;
    standard.assert_ok();
    assert_eq!(standard.json()["success"], true);

    let denied = app
        .post("/api/pharmacy/manual-sales")
        .acting_as(&user())
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({}))
        .await;
    denied.assert_status(403);

    let final_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(final_count, 2);
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn daily_quantity_overflow_requires_the_explicit_override(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;
    laravel::db::query!(
        "INSERT INTO packages (id, name, price, bandage_qty, unit_code) VALUES (103, 'Paket Synthetic Over Limit', 9000, 31, 'roxwood')"
    )
    .insert()
    .await?;

    let first_form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    let first_token = first_form.json()["txToken"].as_str().unwrap().to_owned();
    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&first_form)
        .form([
            ("tx_token", first_token.as_str()),
            ("consumer_name", "OVERLIMIT-1"),
            ("package_ids[]", "103"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");
    let rejected_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(rejected_count, 0);

    let second_form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    let second_token = second_form.json()["txToken"].as_str().unwrap().to_owned();
    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&second_form)
        .form([
            ("tx_token", second_token.as_str()),
            ("consumer_name", "OVERLIMIT-2"),
            ("package_ids[]", "103"),
            ("force_overlimit", "1"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");
    let stored_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(stored_count, 1);
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn online_capacity_is_checked_before_sale_insertion(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;
    laravel::db::query!("UPDATE farmasi_online_settings SET max_online_medics = 1")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_farmasi_status (user_id, status) VALUES (99, 'online')")
        .insert()
        .await?;

    let form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    let token = form.json()["txToken"].as_str().unwrap().to_owned();
    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&form)
        .form([
            ("tx_token", token.as_str()),
            ("consumer_name", "CAPACITY-1"),
            ("package_ids[]", "101"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");

    let sale_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(sale_count, 0);
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn active_consumer_blacklist_blocks_the_sale(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;
    laravel::db::query!(
        "CREATE TABLE consumer_blacklist (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, consumer_name_key VARCHAR(255) NOT NULL, unit_code VARCHAR(20) NOT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "INSERT INTO consumer_blacklist (consumer_name_key, unit_code, is_active) VALUES ('BLOCK123', 'alta', 1)"
    )
    .insert()
    .await?;
    let form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    let token = form.json()["txToken"].as_str().unwrap().to_owned();

    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&form)
        .form([
            ("tx_token", token.as_str()),
            ("consumer_name", "block123"),
            ("package_ids[]", "101"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");

    let sale_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(sale_count, 0);
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn custom_package_combines_selected_items_into_one_sale_row(app: Application) -> laravel::Result<()> {
    let _fixture_guard = FARMASI_FIXTURE_LOCK.lock().await;
    create_sales_tables().await?;
    let form = app.get("/api/ui/pharmacy-sales-form").acting_as(&user()).await;
    let token = form.json()["txToken"].as_str().unwrap().to_owned();
    app.post("/actions/store_pharmacy_sale.php")
        .acting_as(&user())
        .with_cookies_from(&form)
        .form([
            ("tx_token", token.as_str()),
            ("consumer_name", "CUSTOM-123"),
            ("package_ids[]", "101"),
            ("package_ids[]", "102"),
            ("custom_package", "1"),
        ])
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");

    let sale_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(sale_count, 1);
    let custom_row: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM sales WHERE package_name = 'Paket Custom' AND price = 3000 AND qty_bandage = 5 AND qty_ifaks = 2"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(custom_row, 1);
    Ok(())
}
