use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn document_search_test_app() -> Application {
    let database_url = std::env::var("EMS2_DOCUMENT_SEARCH_TEST_DATABASE_URL")
        .expect("EMS2_DOCUMENT_SEARCH_TEST_DATABASE_URL must target a loopback synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && database_url.contains("@127.0.0.1:")
            && database_url.ends_with("/ems2_document_search_test"),
        "document search fixtures may only use loopback ems2_document_search_test"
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

fn user(id: i64, unit: &str, all_units: bool) -> User {
    User {
        id,
        full_name: format!("Synthetic Document Search User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some(unit.to_owned()),
        can_view_all_units: Some(all_units),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS document_files, document_folders")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE document_folders (id INT NOT NULL PRIMARY KEY, unit_code VARCHAR(20) NOT NULL, division VARCHAR(60) NOT NULL, parent_id INT NULL, name VARCHAR(150) NOT NULL, sort_order INT NOT NULL DEFAULT 0)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE document_files (id INT NOT NULL PRIMARY KEY, unit_code VARCHAR(20) NOT NULL, folder_id INT NOT NULL, division VARCHAR(60) NOT NULL, title VARCHAR(255) NOT NULL, file_ext VARCHAR(10) NULL, tags VARCHAR(255) NULL, extracted_text LONGTEXT NULL, extraction_status ENUM('pending','done','unsupported','failed','manual') NOT NULL DEFAULT 'pending', created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL, FULLTEXT KEY ftx_document_files_search (title, tags, extracted_text))")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO document_folders (id, unit_code, division, parent_id, name, sort_order) VALUES (1, 'roxwood', 'Medis', NULL, 'Synthetic Policies', 1), (2, 'roxwood', 'Human Resource', 1, 'Safety', 1), (3, 'alta', 'Medis', NULL, 'Alta Private', 1)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO document_files (id, unit_code, folder_id, division, title, file_ext, tags, extracted_text, extraction_status, created_at, updated_at) VALUES (11, 'roxwood', 2, 'Human Resource', 'Synthetic Safety Policy', 'pdf', 'operations', 'A synthetic safety procedure for staff. <script>alert(1)</script>', 'done', NOW(), NOW()), (12, 'alta', 3, 'Medis', 'Synthetic Safety Policy Alta', 'pdf', 'operations', 'A separate safety procedure for another unit.', 'done', NOW(), NOW()), (13, 'roxwood', 2, 'Human Resource', 'Synthetic Pending Safety', 'docx', 'operations', 'A safety procedure awaiting extraction.', 'pending', NOW(), NOW()), (14, 'roxwood', 2, 'Human Resource', 'Synthetic Manual Safety', 'pdf', 'operations', 'A manually indexed safety procedure.', 'manual', NOW(), NOW())")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = document_search_test_app)]
async fn document_search_is_unit_scoped_snippet_safe_and_rate_limited(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let short = app
        .get("/ajax/document_search.php?q=x")
        .acting_as(&user(8001, "roxwood", false))
        .await
        .assert_ok()
        .json();
    assert_eq!(short, serde_json::json!({ "items": [] }));

    let response = app
        .get("/ajax/document_search.php?q=safety%20procedure")
        .acting_as(&user(8001, "roxwood", false))
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    assert!(
        response
            .header("cache-control")
            .unwrap_or_default()
            .contains("no-store")
    );
    let body = response.assert_ok().json();
    let items = body["items"].as_array().expect("document response items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], 11);
    assert_eq!(items[0]["breadcrumb"], "Synthetic Policies / Safety");
    assert_eq!(items[0]["ext"], "pdf");
    assert!(
        items[0]["snippet"]
            .as_str()
            .unwrap()
            .contains("<mark>safety procedure</mark>")
    );
    assert!(items[0]["snippet"].as_str().unwrap().contains("&lt;script&gt;"));
    assert!(!items[0]["snippet"].as_str().unwrap().contains("<script>"));
    assert!(items.iter().all(|item| item["id"] != 12));
    assert!(!body.to_string().contains("Alta Private"));

    let all_units = app
        .get("/ajax/document_search.php?q=safety%20procedure&unit=alta")
        .acting_as(&user(8002, "roxwood", true))
        .await
        .assert_ok()
        .json();
    assert!(
        all_units["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == 12)
    );

    for _ in 0..40 {
        app.get("/ajax/document_search.php?q=x")
            .acting_as(&user(8001, "roxwood", false))
            .with_ip([127, 0, 0, 9])
            .await
            .assert_ok();
    }
    let blocked = app
        .get("/ajax/document_search.php?q=x")
        .acting_as(&user(8001, "roxwood", false))
        .with_ip([127, 0, 0, 9])
        .await;
    assert_eq!(blocked.status(), 429);
    let retry_after = blocked.header("retry-after").expect("429 includes Retry-After");
    assert!(retry_after.parse::<u64>().unwrap_or_default() > 0);
    let payload = blocked.json();
    assert_eq!(payload["message"], "Pencarian terlalu sering. Coba lagi nanti.");
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));
    app.get("/ajax/document_search.php?q=x")
        .acting_as(&user(8001, "roxwood", false))
        .with_ip([127, 0, 0, 10])
        .await
        .assert_ok();
    app.get("/ajax/document_search.php?q=safety").await.assert_status(401);
    Ok(())
}
