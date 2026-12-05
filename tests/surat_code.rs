use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn surat_code_test_app() -> Application {
    let database_url = std::env::var("EMS2_SURAT_CODE_TEST_DATABASE_URL")
        .expect("EMS2_SURAT_CODE_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_surat_code_test"),
        "surat-code tests may only use loopback ems2_surat_code_test"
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

fn user(role: &str, division: &str) -> User {
    User {
        id: 92,
        full_name: "Synthetic Secretary Code Tester".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: role.to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    let today = laravel::now()
        .in_tz("Asia/Jakarta")
        .map(|now| now.format("%Y-%m-%d"))
        .unwrap_or_else(|_| laravel::now().format("%Y-%m-%d"));
    let timestamp = format!("{today} 12:00:00");
    laravel::db::query!("DROP TABLE IF EXISTS secretary_file_records, secretary_confidential_letters, secretary_internal_coordinations, secretary_visit_agendas, meeting_minutes, outgoing_letters, incoming_letters")
        .update().await?;
    laravel::db::query!("CREATE TABLE incoming_letters (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, letter_code VARCHAR(120) NULL, institution_name VARCHAR(255) NULL, submitted_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE outgoing_letters (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, outgoing_code VARCHAR(120) NULL, institution_name VARCHAR(255) NULL, created_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE meeting_minutes (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, minutes_code VARCHAR(120) NULL, meeting_date DATE NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_visit_agendas (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, agenda_code VARCHAR(120) NULL, visit_date DATE NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_internal_coordinations (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, coordination_code VARCHAR(120) NULL, coordination_date DATE NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_confidential_letters (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, register_code VARCHAR(120) NULL, letter_date DATE NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_file_records (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, file_code VARCHAR(120) NULL, document_date DATE NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO incoming_letters (letter_code, institution_name, submitted_at) VALUES ('005/SM-SR/RH/XII/2026', 'Synthetic Clinic', {timestamp}), ('legacy-code', 'Synthetic Clinic', {timestamp})")
        .insert().await?;
    laravel::db::query!("INSERT INTO outgoing_letters (id, outgoing_code, institution_name, created_at) VALUES (88, '001/SK-SR/RH/XII/2026', 'University of San Andreas', {timestamp})")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = surat_code_test_app)]
async fn code_generation_preserves_sequences_prefixes_references_and_access(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let incoming = app
        .get("/ajax/generate_surat_code.php?type=incoming&institution_name=Ministry%20of%20Health%20and%20Safety")
        .acting_as(&user("Manager", "Medis"))
        .await;
    incoming.assert_ok();
    assert_eq!(incoming.json()["success"], true);
    assert!(incoming.json()["code"].as_str().unwrap().starts_with("006/SM-MHS/RH/"));

    let incoming_post = app
        .post("/ajax/generate_surat_code.php")
        .acting_as(&user("Manager", "Medis"))
        .form([
            ("type", "incoming"),
            ("institution_name", "Ministry of Health and Safety"),
        ])
        .await;
    incoming_post.assert_ok();
    assert_eq!(incoming_post.json()["code"], incoming.json()["code"]);

    let minutes = app
        .get("/ajax/generate_surat_code.php?type=minutes&date=2026-12-05&outgoing_letter_id=88")
        .acting_as(&user("Staff", "Secretary"))
        .await;
    minutes.assert_ok();
    assert_eq!(minutes.json()["code"], "001/NOT-USA/RH/XII/2026");

    let confidential = app.get("/ajax/generate_surat_code.php?type=confidential&letter_direction=outgoing&counterparty_name=City%20Hospital&date=2026-12-05")
        .acting_as(&user("Manager", "Medis")).await;
    confidential.assert_ok();
    assert_eq!(confidential.json()["code"], "001/SKR-CH/RH/XII/2026");
    assert_eq!(
        confidential.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );

    let outgoing = app
        .get("/ajax/generate_surat_code.php?type=outgoing&institution_name=City%20Hospital")
        .acting_as(&user("Manager", "Medis"))
        .await;
    outgoing.assert_ok();
    assert!(outgoing.json()["code"].as_str().unwrap().starts_with("002/SK-CH/RH/"));

    for (query, expected) in [
        (
            "type=visit_agenda&date=2026-12-05&institution_name=City%20Hospital",
            "001/AGD-CH/RH/XII/2026",
        ),
        (
            "type=internal_coordination&date=2026-12-05&institution_name=City%20Hospital",
            "001/KOR-CH/RH/XII/2026",
        ),
        (
            "type=secretary_file&file_category=report&date=2026-12-05&counterparty_name=Alpha%20Group",
            "001/LPR-AG/RH/XII/2026",
        ),
        (
            "type=confidential&counterparty_name=City%20Hospital&date=2026-12-05",
            "001/SMR-CH/RH/XII/2026",
        ),
    ] {
        let response = app
            .get(format!("/ajax/generate_surat_code.php?{query}"))
            .acting_as(&user("Staff", "Secretary"))
            .await;
        response.assert_ok();
        assert_eq!(response.json()["code"], expected, "{query}");
    }

    let denied = app
        .get("/ajax/generate_surat_code.php?type=incoming&institution_name=Clinic")
        .acting_as(&user("Staff", "Medis"))
        .await;
    denied.assert_status(403);
    assert_eq!(denied.json()["message"], "Akses ditolak.");

    let invalid = app.get("/ajax/generate_surat_code.php?type=secretary_file&file_category=unknown&date=2026-12-05&counterparty_name=Clinic")
        .acting_as(&user("Staff", "Secretary")).await;
    invalid.assert_status(422);
    assert_eq!(invalid.json()["message"], "Jenis file tidak valid.");

    app.get("/ajax/generate_surat_code.php?type=incoming&institution_name=Clinic")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}
