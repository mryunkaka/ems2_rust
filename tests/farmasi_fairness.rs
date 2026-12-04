use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user() -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Pharmacy Staff".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("trainee".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixtures() -> laravel::Result<()> {
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NOT NULL, position VARCHAR(100) NULL)")
        .update()
        .await?;
    laravel::db::query!(
        "CREATE TABLE user_farmasi_status (user_id INT NOT NULL PRIMARY KEY, status ENUM('online','offline') NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!("CREATE TABLE sales (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL, created_at DATETIME NOT NULL)")
        .update()
        .await?;

    let rows = [
        (42, "Synthetic Pharmacy Staff", "trainee", "online"),
        (43, "Synthetic Lowest Counter", "paramedic", "online"),
        (44, "Synthetic Offline Staff", "trainee", "offline"),
    ];
    for (id, name, position, status) in rows {
        laravel::db::query!("INSERT INTO user_rh (id, full_name, position) VALUES ({id}, {name}, {position})")
            .insert()
            .await?;
        laravel::db::query!("INSERT INTO user_farmasi_status (user_id, status) VALUES ({id}, {status})")
            .insert()
            .await?;
    }

    for medic_user_id in std::iter::repeat_n(42, 12).chain(std::iter::once(43)) {
        laravel::db::query!("INSERT INTO sales (medic_user_id, created_at) VALUES ({medic_user_id}, NOW())")
            .insert()
            .await?;
    }
    Ok(())
}

#[laravel::test]
async fn fairness_blocks_only_when_an_online_medic_is_ten_transactions_behind(app: Application) -> laravel::Result<()> {
    create_fixtures().await?;
    let response = app.get("/actions/get_fairness_status.php").acting_as(&user()).await;
    response.assert_ok();
    assert_eq!(
        response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate")
    );
    let blocked = response.json();
    assert_eq!(blocked["blocked"], true);
    assert_eq!(blocked["selisih"], 11);
    assert_eq!(blocked["threshold"], 10);
    assert_eq!(blocked["user_status"], "online");
    assert_eq!(blocked["medic_name"], "Synthetic Lowest Counter");
    assert_eq!(blocked["medic_jabatan"], "paramedic");
    assert_eq!(blocked["total_transaksi"], 1);

    laravel::db::query!("INSERT INTO sales (medic_user_id, created_at) VALUES (43, NOW()), (43, NOW())")
        .insert()
        .await?;
    let below_threshold = app
        .get("/actions/get_fairness_status.php")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(below_threshold["blocked"], false);
    assert_eq!(below_threshold["selisih"], 9);

    laravel::db::query!("UPDATE user_farmasi_status SET status = 'offline' WHERE user_id = 42")
        .update()
        .await?;
    let offline = app
        .get("/actions/get_fairness_status.php")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(offline["blocked"], false);
    assert_eq!(offline["selisih"], 0);
    assert_eq!(offline["user_status"], "offline");

    Ok(())
}

#[laravel::test]
async fn fairness_requires_an_authenticated_session(app: Application) {
    app.get("/actions/get_fairness_status.php")
        .await
        .assert_redirect_contains("/auth/login.php");
}
