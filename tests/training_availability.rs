use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;
use tokio::sync::Mutex;

static TEST_DATABASE_LOCK: Mutex<()> = Mutex::const_new(());

fn availability_test_app() -> Application {
    let database_url = std::env::var("TRAINING_AVAILABILITY_TEST_DATABASE_URL")
        .expect("TRAINING_AVAILABILITY_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_training_availability_test"),
        "availability fixtures may only use loopback ems2_training_availability_test"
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

fn trainee() -> User {
    User {
        id: 21,
        full_name: "Synthetic Online Trainee".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("RH".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("trainee".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS training_group_members, training_groups, training_user_availability_sessions, training_user_availability, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT PRIMARY KEY, full_name VARCHAR(120) NOT NULL, role VARCHAR(40) NOT NULL, division VARCHAR(40) NULL, unit_code VARCHAR(20) NULL, position VARCHAR(40) NULL, batch INT NULL, jenis_kelamin VARCHAR(20) NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE training_user_availability (user_id INT PRIMARY KEY, status ENUM('online','offline') NOT NULL DEFAULT 'offline', last_activity_at DATETIME NULL, last_confirm_at DATETIME NULL, current_session_number INT NOT NULL DEFAULT 0, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE training_user_availability_sessions (id INT AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, session_number INT NOT NULL DEFAULT 1, session_start DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, session_end DATETIME NULL, duration_seconds INT NULL, end_reason VARCHAR(50) NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, KEY idx_training_availability_sessions_user_open (user_id, session_end), KEY idx_training_availability_sessions_user_number (user_id, session_number))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE training_groups (id INT PRIMARY KEY, unit_code VARCHAR(20) NOT NULL, batch INT NOT NULL, group_code VARCHAR(20) NOT NULL, group_name VARCHAR(100) NOT NULL, target_member_count INT NOT NULL DEFAULT 0, status VARCHAR(20) NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE training_group_members (id INT AUTO_INCREMENT PRIMARY KEY, group_id INT NOT NULL, user_id INT NOT NULL, member_role VARCHAR(20) NOT NULL, assignment_source VARCHAR(40) NOT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1, assigned_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, unassigned_at DATETIME NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, division, unit_code, position, batch, jenis_kelamin) VALUES (20, 'Synthetic Existing Trainee', 'Staff', 'RH', 'roxwood', 'trainee', 1, 'Perempuan')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, division, unit_code, position, batch, jenis_kelamin) VALUES (21, 'Synthetic Online Trainee', 'Staff', 'RH', 'roxwood', 'trainee', 1, 'Perempuan')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, division, unit_code, position, batch, jenis_kelamin) VALUES (22, 'Synthetic Male Trainee', 'Staff', 'RH', 'roxwood', 'trainee', 1, 'Laki-laki')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, division, unit_code, position, batch, jenis_kelamin) VALUES (30, 'Synthetic Online Mentor', 'Manager', 'RH', 'roxwood', 'Manager', 0, 'Laki-laki')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, division, unit_code, position, batch, jenis_kelamin) VALUES (31, 'Synthetic Alta User', 'Manager', 'RH', 'alta', 'Manager', 0, 'Laki-laki')")
        .insert()
        .await?;
    laravel::db::query!(
        "INSERT INTO training_user_availability (user_id, status) VALUES (20, 'online'), (22, 'online'), (30, 'online'), (31, 'online')"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO training_groups (id, unit_code, batch, group_code, group_name, target_member_count, status) VALUES (101, 'roxwood', 1, 'B01-G01', 'Synthetic Group One', 2, 'active'), (102, 'roxwood', 1, 'B01-G02', 'Synthetic Group Two', 2, 'active')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO training_group_members (group_id, user_id, member_role, assignment_source, is_active) VALUES (101, 20, 'trainee', 'generated', 1)")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = availability_test_app)]
async fn online_status_creates_one_session_and_fills_balanced_groups_transactionally(
    app: Application,
) -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().await;
    create_fixture().await?;

    let response = app
        .post("/api/ui/user-availability")
        .acting_as(&trainee())
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({ "status": "online" }))
        .await;
    response.assert_ok();
    assert_eq!(response.json()["status"], "online");
    app.assert_database_has(
        "training_user_availability_sessions",
        json!({
            "user_id": 21,
            "session_number": 1,
            "session_end": null,
        }),
    )
    .await;
    app.assert_database_has(
        "training_group_members",
        json!({
            "group_id": 102,
            "user_id": 21,
            "member_role": "trainee",
            "assignment_source": "auto_online_fill",
            "is_active": 1,
        }),
    )
    .await;
    app.assert_database_has(
        "training_group_members",
        json!({
        "group_id": 102,
            "user_id": 22,
            "member_role": "trainee",
            "assignment_source": "auto_online_fill",
            "is_active": 1,
        }),
    )
    .await;
    app.assert_database_has(
        "training_group_members",
        json!({
            "group_id": 101,
            "user_id": 30,
            "member_role": "mentor",
            "assignment_source": "auto_online_fill",
            "is_active": 1,
        }),
    )
    .await;

    app.post("/api/ui/user-availability")
        .acting_as(&trainee())
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({ "status": "online" }))
        .await
        .assert_ok();
    app.assert_database_count("training_user_availability_sessions", 1)
        .await;
    app.assert_database_count("training_group_members", 4).await;

    app.post("/api/ui/user-availability")
        .acting_as(&trainee())
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({ "status": "offline" }))
        .await
        .assert_ok();
    app.assert_database_has(
        "training_user_availability",
        json!({ "user_id": 21, "status": "offline", "current_session_number": 0 }),
    )
    .await;
    app.assert_database_has(
        "training_user_availability_sessions",
        json!({ "user_id": 21, "session_number": 1, "end_reason": "manual_offline" }),
    )
    .await;
    Ok(())
}

#[laravel::test(app = availability_test_app)]
async fn online_roster_is_limited_to_the_callers_effective_unit(app: Application) -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().await;
    create_fixture().await?;

    let response = app.get("/api/ui/user-availability").acting_as(&trainee()).await;
    response.assert_ok();
    let online_ids: Vec<i64> = response.json()["online_users"]
        .as_array()
        .expect("online roster")
        .iter()
        .filter_map(|user| user["id"].as_i64())
        .collect();
    assert!(online_ids.contains(&20));
    assert!(online_ids.contains(&22));
    assert!(online_ids.contains(&30));
    assert!(!online_ids.contains(&31));
    Ok(())
}

#[laravel::test(app = availability_test_app)]
async fn available_manager_search_matches_online_unit_scope_and_rate_limit(app: Application) -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().await;
    create_fixture().await?;

    let empty = app
        .get("/ajax/search_available_managers.php?q=é")
        .acting_as(&trainee())
        .await
        .assert_ok()
        .json();
    assert_eq!(empty, json!([]));

    let roxwood = app
        .get("/ajax/search_available_managers.php?q=synthetic")
        .acting_as(&trainee())
        .await
        .assert_ok()
        .json();
    assert_eq!(roxwood.as_array().map(Vec::len), Some(1));
    assert_eq!(roxwood[0]["id"], 30);
    assert_eq!(roxwood[0]["role"], "Head Manager");
    assert_eq!(roxwood[0]["position"], "Manager");

    let alta = app
        .get("/ajax/search_available_managers.php?q=synthetic&unit_code=rs_alta")
        .acting_as(&trainee())
        .await
        .assert_ok()
        .json();
    assert_eq!(alta.as_array().map(Vec::len), Some(1));
    assert_eq!(alta[0]["id"], 31);

    for _ in 0..19 {
        app.get("/ajax/search_available_managers.php?q=x")
            .acting_as(&trainee())
            .with_ip([127, 0, 0, 9])
            .await
            .assert_ok();
    }
    app.get("/ajax/search_available_managers.php?q=x")
        .acting_as(&trainee())
        .with_ip([127, 0, 0, 9])
        .await
        .assert_ok();
    let blocked = app
        .get("/ajax/search_available_managers.php?q=x")
        .acting_as(&trainee())
        .with_ip([127, 0, 0, 9])
        .await;
    assert_eq!(blocked.status(), 429);
    let retry_after = blocked.header("retry-after").expect("429 includes Retry-After");
    assert!(retry_after.parse::<u64>().unwrap_or_default() > 0);
    let payload = blocked.json();
    assert_eq!(payload["message"], "Pencarian terlalu sering. Coba lagi nanti.");
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));
    app.get("/ajax/search_available_managers.php?q=x")
        .acting_as(&trainee())
        .with_ip([127, 0, 0, 10])
        .await
        .assert_ok();

    Ok(())
}
