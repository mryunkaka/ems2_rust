use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;
use tokio::sync::Mutex;

static TEST_DATABASE_LOCK: Mutex<()> = Mutex::const_new(());

fn cooperation_test_app() -> Application {
    let database_url = std::env::var("COOPERATION_STATUS_TEST_DATABASE_URL")
        .expect("COOPERATION_STATUS_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_cooperation_status_test"),
        "cooperation fixtures may only use loopback ems2_cooperation_status_test"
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

fn staff(unit_code: &str, can_view_all_units: bool) -> User {
    User {
        id: 42,
        full_name: "Synthetic Pharmacy Medic".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some(unit_code.to_owned()),
        can_view_all_units: Some(can_view_all_units),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS sales, general_affair_cooperation_packages, general_affair_cooperation_members, general_affair_cooperations, packages")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE general_affair_cooperations (id INT PRIMARY KEY, institution_name VARCHAR(120) NOT NULL, period_type VARCHAR(20) NOT NULL, notes TEXT NULL, unit_code VARCHAR(20) NOT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE general_affair_cooperation_members (id INT PRIMARY KEY, cooperation_id INT NOT NULL, citizen_id VARCHAR(30) NOT NULL, member_name VARCHAR(120) NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE general_affair_cooperation_packages (id INT PRIMARY KEY, cooperation_id INT NOT NULL, package_id INT NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE packages (id INT PRIMARY KEY, name VARCHAR(100) NOT NULL, price INT NOT NULL, bandage_qty INT NOT NULL DEFAULT 0, ifaks_qty INT NOT NULL DEFAULT 0, painkiller_qty INT NOT NULL DEFAULT 0, unit_code VARCHAR(20) NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE sales (id INT PRIMARY KEY AUTO_INCREMENT, cooperation_id INT NULL, cooperation_member_id INT NULL, package_id INT NOT NULL, cooperation_claimed_free TINYINT(1) NOT NULL DEFAULT 0, cooperation_period_key VARCHAR(20) NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, original_price INT NOT NULL DEFAULT 0, cooperation_discount_amount INT NOT NULL DEFAULT 0, cooperation_period_type VARCHAR(20) NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO general_affair_cooperations VALUES (7, 'Synthetic Institution', 'daily', '[CLAIM_SCOPE:PER_PERSON]\\n[BANDAGE_QTY:8]\\nSynthetic note', 'roxwood', 1), (8, 'Alta Institution', 'daily', '', 'alta', 1)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO general_affair_cooperation_members VALUES (70, 7, 'ABC123456', 'Synthetic Member', 1), (80, 8, 'ABC123456', 'Other Unit Member', 1)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO packages VALUES (101, 'Synthetic Bandage', 1000, 5, 0, 0, 'roxwood'), (201, 'Alta Package', 1500, 0, 0, 2, 'alta')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO general_affair_cooperation_packages VALUES (1, 7, 101), (2, 8, 201)")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = cooperation_test_app)]
async fn returns_member_packages_and_marks_claims_only_inside_member_scope(app: Application) -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().await;
    create_fixture().await?;

    let first = app
        .get("/ajax/get_cooperation_member_status.php?citizen_id=abc-123456")
        .acting_as(&staff("roxwood", false))
        .await;
    first.assert_ok();
    let payload = first.json();
    assert_eq!(payload["is_cooperation_member"], true);
    assert_eq!(payload["member"]["member_id"], 70);
    assert_eq!(payload["member"]["citizen_id"], "ABC123456");
    assert_eq!(payload["member"]["notes"], "Synthetic note");
    assert_eq!(payload["member"]["medicine_qtys"]["bandage_qty"], 8);
    assert_eq!(payload["member"]["packages"][0]["id"], 101);
    assert_eq!(payload["member"]["packages"][0]["claimed_in_period"], false);

    let period_key = payload["member"]["period_meta"]["key"]
        .as_str()
        .expect("period key")
        .to_owned();
    laravel::db::query!("INSERT INTO sales (cooperation_id, cooperation_member_id, package_id, cooperation_claimed_free, cooperation_period_key) VALUES (7, 70, 101, 1, {period_key})")
        .insert()
        .await?;

    let after_claim = app
        .post("/api/pharmacy/cooperation-member-status")
        .acting_as(&staff("roxwood", false))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({ "citizen_id": "ABC123456", "unit": "roxwood" }))
        .await;
    after_claim.assert_ok();
    let payload = after_claim.json();
    assert_eq!(payload["member"]["used_package_ids"][0], 101);
    assert_eq!(payload["member"]["packages"][0]["claimed_in_period"], true);
    Ok(())
}

#[laravel::test(app = cooperation_test_app)]
async fn rejects_numeric_or_other_unit_identifiers_without_leaking_member_data(
    app: Application,
) -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().await;
    create_fixture().await?;
    let numeric = app
        .get("/ajax/get_cooperation_member_status.php?citizen_id=12345678")
        .acting_as(&staff("roxwood", false))
        .await;
    numeric.assert_ok();
    assert_eq!(numeric.json()["is_cooperation_member"], false);

    let other_unit = app
        .get("/ajax/get_cooperation_member_status.php?citizen_id=ABC123456&unit=alta")
        .acting_as(&staff("roxwood", true))
        .await;
    other_unit.assert_ok();
    assert_eq!(other_unit.json()["is_cooperation_member"], true);
    assert_eq!(other_unit.json()["member"]["member_id"], 80);
    assert_eq!(other_unit.json()["member"]["packages"][0]["id"], 201);
    Ok(())
}
