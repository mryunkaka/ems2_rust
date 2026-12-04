use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user(position: &str, unit: &str) -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Pharmacy Staff".to_owned(),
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

async fn create_sales_tables() -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NOT NULL, position VARCHAR(100) NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE sales (id INT NOT NULL PRIMARY KEY, medic_name VARCHAR(100) NOT NULL, unit_code VARCHAR(40) NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE farmasi_activities (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, activity_type VARCHAR(40) NOT NULL, medic_user_id INT NOT NULL, medic_name VARCHAR(100) NOT NULL, description VARCHAR(255) NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, position) VALUES (42, 'Synthetic Pharmacy Staff', 'Medic')"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "INSERT INTO sales (id, medic_name, unit_code) VALUES (101, 'Synthetic Pharmacy Staff', 'roxwood'), (102, 'Another Synthetic Medic', 'roxwood'), (103, 'Synthetic Pharmacy Staff', 'alta')"
    )
    .insert()
    .await?;
    Ok(())
}

#[laravel::test]
async fn deletes_only_selected_sales_owned_by_the_authenticated_medic_in_their_unit(
    app: Application,
) -> laravel::Result<()> {
    create_sales_tables().await?;

    app.post("/actions/delete_pharmacy_sales.php")
        .acting_as(&user("Medic", "roxwood"))
        .form([("sale_ids[]", "101"), ("sale_ids[]", "102"), ("sale_ids[]", "103")])
        .await
        .assert_redirect_contains("/dashboard/rekap_farmasi.php");

    let remaining: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining, 2);
    let deleted_owner_sale: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales WHERE id = 101")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(deleted_owner_sale, 0);
    let activity_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_activities WHERE activity_type = 'delete' AND medic_user_id = 42"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(activity_count, 1);

    Ok(())
}

#[laravel::test]
async fn trainees_cannot_delete_pharmacy_sales(app: Application) -> laravel::Result<()> {
    create_sales_tables().await?;

    app.post("/actions/delete_pharmacy_sales.php")
        .acting_as(&user("Trainee", "roxwood"))
        .form([("sale_ids[]", "101")])
        .await
        .assert_forbidden();

    let remaining: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining, 3);

    Ok(())
}

#[laravel::test]
async fn an_empty_sale_selection_does_not_delete_any_transaction(app: Application) -> laravel::Result<()> {
    create_sales_tables().await?;

    app.post("/actions/delete_pharmacy_sales.php")
        .acting_as(&user("Medic", "roxwood"))
        .form([("_token", "synthetic-csrf-token")])
        .await
        .assert_redirect();

    let remaining: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM sales")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining, 3);

    Ok(())
}
