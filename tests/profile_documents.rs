use app::models::User;
use laravel::hash::PasswordHash;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

fn profile_documents_app() -> Application {
    let database_url = std::env::var("EMS2_PROFILE_DOCS_TEST_DATABASE_URL")
        .expect("EMS2_PROFILE_DOCS_TEST_DATABASE_URL must point to loopback ems2_profile_docs_test");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_profile_docs_test"),
        "profile document tests may only use loopback ems2_profile_docs_test"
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

fn staff() -> User {
    User {
        id: 42,
        full_name: "Synthetic Document Owner".to_owned(),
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

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS user_rh").update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, file_ktp VARCHAR(255) NULL, file_sim VARCHAR(255) NULL, file_kta VARCHAR(255) NULL, file_skb VARCHAR(255) NULL, file_kontrak_kerja VARCHAR(255) NULL, sertifikat_heli VARCHAR(255) NULL, sertifikat_operasi VARCHAR(255) NULL, sertifikat_pelatihan VARCHAR(255) NULL, file_visum VARCHAR(255) NULL, sertifikat_operasi_plastik VARCHAR(255) NULL, sertifikat_operasi_kecil VARCHAR(255) NULL, sertifikat_operasi_besar VARCHAR(255) NULL, sertifikat_class_co_asst VARCHAR(255) NULL, sertifikat_class_paramedic VARCHAR(255) NULL, dokumen_lainnya TEXT NULL)")
        .update()
        .await?;
    Ok(())
}

#[laravel::test(app = profile_documents_app)]
async fn profile_documents_list_and_serve_only_the_authenticated_users_private_files(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    create_tables().await?;
    let ktp_path = "storage/user_docs/user_42-synthetic/file_ktp.png";
    let extra_path = "storage/user_docs/user_42-synthetic/academy_aa11.png";
    let other_path = "storage/user_docs/user_43-synthetic/file_ktp.png";
    storage::put("user_docs/user_42-synthetic/file_ktp.png", b"synthetic-png").await?;
    storage::put("user_docs/user_42-synthetic/academy_aa11.png", b"synthetic-extra").await?;
    storage::put("user_docs/user_43-synthetic/file_ktp.png", b"other-user").await?;
    let extras = json!([{"id": "aa11", "name": "Synthetic extra", "path": extra_path}]).to_string();
    laravel::db::query!("INSERT INTO user_rh (id, file_ktp, dokumen_lainnya) VALUES (42, {ktp_path}, {extras}), (43, {other_path}, NULL)")
        .insert()
        .await?;

    app.get("/account/documents").await.assert_redirect_contains("/login");
    app.get("/account/documents").acting_as(&staff()).await.assert_ok();
    app.get("/api/ui/profile-documents")
        .await
        .assert_redirect_contains("/login");
    let listed = app
        .get("/api/ui/profile-documents")
        .acting_as(&staff())
        .await
        .assert_ok()
        .json();
    assert_eq!(listed["documents"].as_array().unwrap().len(), 2);
    assert_eq!(listed["documents"][0]["field"], "file_ktp");
    assert_eq!(
        listed["documents"][0]["preview_url"],
        "/actions/profile-documents?field=file_ktp"
    );
    assert_eq!(listed["documents"][1]["label"], "Synthetic extra");
    assert_eq!(
        listed["documents"][1]["preview_url"],
        "/actions/profile-documents?field=dokumen_lainnya&document_index=0"
    );
    assert!(listed.to_string().find("storage/user_docs").is_none());

    let preview = app
        .get("/actions/profile-documents?field=file_ktp")
        .acting_as(&staff())
        .await;
    preview.assert_ok();
    assert_eq!(preview.header("content-type"), Some("image/png"));
    assert_eq!(
        preview.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert_eq!(
        preview.header("content-security-policy"),
        Some("sandbox; default-src 'none'")
    );

    let download = app
        .get("/actions/profile-documents?field=dokumen_lainnya&document_index=0&download=1")
        .acting_as(&staff())
        .await;
    download.assert_ok();
    assert!(
        download
            .header("content-disposition")
            .is_some_and(|value| value.starts_with("attachment;"))
    );

    app.get("/actions/profile-documents?field=file_sim")
        .acting_as(&staff())
        .await
        .assert_status(404);
    app.get("/actions/profile-documents?field=unknown")
        .acting_as(&staff())
        .await
        .assert_status(404);
    disk.assert_exists("user_docs/user_42-synthetic/file_ktp.png").await;
    Ok(())
}
