use app::models::UserRh;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn restaurant_consumption_uses_server_prices_and_protects_documents(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let staff = create_user("Consumption QA Staff", "Staff").await?;
    let manager = create_user("Consumption QA Manager", "Director").await?;
    let other = create_user("Consumption QA Other", "Staff").await?;
    laravel::db::query!("INSERT INTO restaurant_settings (restaurant_name, price_per_packet, tax_percentage, is_active) VALUES ('QA Restaurant', 400, 5, 1)")
        .statement().await?;
    let row = laravel::db::query!("SELECT id FROM restaurant_settings WHERE restaurant_name = 'QA Restaurant'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let restaurant_id = id.to_string();
    app.get("/dashboard/restaurant-consumptions")
        .await
        .assert_redirect_to("/login");
    app.post("/dashboard/restaurant-consumptions")
        .acting_as(&staff)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .form([
            ("restaurant_id", restaurant_id.as_str()),
            ("delivery_date", "2026-12-17"),
            ("delivery_time", "10:30"),
            ("packet_count", "3"),
            ("notes", "QA"),
        ])
        .await
        .assert_redirect();
    let row =
        laravel::db::query!("SELECT id, total_amount::text AS total FROM restaurant_consumptions WHERE notes = 'QA'")
            .select_one()
            .await?
            .or_abort(500)?;
    let consumption: i32 = row.try_get("id")?;
    let total: String = row.try_get("total")?;
    assert_eq!(total, "1260.00");
    let file = format!("/dashboard/restaurant-consumptions/{consumption}/file");
    app.get(&file).acting_as(&other).await.assert_forbidden();
    app.get(&file).acting_as(&staff).await.assert_ok();
    let update = format!("/dashboard/restaurant-consumptions/{consumption}/update");
    app.post(&update)
        .acting_as(&staff)
        .json(json!({ "restaurant_id": id, "delivery_date": "2026-12-17",
        "delivery_time": "11:30", "packet_count": 2, "notes": "QA updated" }))
        .await
        .assert_forbidden();
    app.post(&update)
        .acting_as(&manager)
        .json(json!({ "restaurant_id": id, "delivery_date": "2026-12-17",
        "delivery_time": "11:30", "packet_count": 2, "notes": "QA updated" }))
        .await
        .assert_redirect();
    let action = format!("/dashboard/restaurant-consumptions/{consumption}/action");
    app.post(&action)
        .acting_as(&staff)
        .json(json!({ "action": "approve" }))
        .await
        .assert_forbidden();
    app.post(&action)
        .acting_as(&manager)
        .json(json!({ "action": "approve" }))
        .await
        .assert_redirect();
    app.post(&action)
        .acting_as(&manager)
        .json(json!({ "action": "paid" }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "restaurant_consumptions",
        json!({ "id": consumption, "status": "paid" }),
    )
    .await;
    app.get("/dashboard/restaurant-consumptions?range=custom&from=2026-12-01&to=2026-12-31")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("consumptions.0.paid_by_name", "Consumption QA Manager")
        .equals("consumptions.0.tax_percentage", "5.00")
        .equals("totals.packets", 2)
        .equals("totals.subtotal", "800.00")
        .equals("totals.tax", "40.00")
        .equals("totals.total", "840.00");
    app.get("/dashboard/restaurant-consumptions?range=custom&from=2026-11-01&to=2026-11-30")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("totals.packets", 0)
        .equals("totals.total", "0");
    laravel::db::query!(
        "UPDATE restaurant_consumptions SET ktp_file = 'storage/restaurant_ktp/legacy_qa.jpg' WHERE id = {consumption}"
    )
    .statement()
    .await?;
    app.get("/dashboard/restaurant-consumptions?range=custom&from=2026-12-01&to=2026-12-31")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("consumptions.0.has_legacy_file", true)
        .equals("consumptions.0.has_local_file", false);
    app.get("/dashboard/restaurant-consumptions/export?range=custom&from=2026-12-01&to=2026-12-31")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.get("/dashboard/restaurant_consumption_export.php?range=custom&from=2026-12-01&to=2026-12-31")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.post("/dashboard/restaurant-consumptions/bulk")
        .acting_as(&manager)
        .json(json!({ "action": "delete", "ids": [consumption] }))
        .await
        .assert_redirect();
    app.get(&file).acting_as(&staff).await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn legacy_consumption_actions_follow_roles_and_status(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let staff = create_user("Legacy Consumption Staff", "Staff").await?;
    let manager = create_user("Legacy Consumption Manager", "Manager").await?;
    let general_affair = create_user("Legacy Consumption GA", "Head Manager").await?;
    let director = create_user("Legacy Consumption Director", "Director").await?;
    laravel::db::query!("UPDATE user_rh SET division = 'General Affair' WHERE id = {general_affair.id}")
        .statement()
        .await?;
    laravel::db::query!("INSERT INTO restaurant_settings (restaurant_name, price_per_packet, tax_percentage, is_active) VALUES ('Legacy QA Restaurant', 400, 5, 1)")
        .statement().await?;
    let row = laravel::db::query!("SELECT id FROM restaurant_settings WHERE restaurant_name = 'Legacy QA Restaurant'")
        .select_one()
        .await?
        .or_abort(500)?;
    let restaurant_id: i32 = row.try_get("id")?;
    let restaurant = restaurant_id.to_string();
    let url = "/dashboard/restaurant_consumption_action.php";
    app.post(&format!("{url}?action=create"))
        .acting_as(&staff)
        .form([
            ("restaurant_id", restaurant.as_str()),
            ("delivery_date", "2026-12-18"),
            ("delivery_time", "10:30"),
            ("packet_count", "3"),
            ("notes", "Legacy QA"),
        ])
        .await
        .assert_json_path("success", true);
    let row = laravel::db::query!("SELECT id FROM restaurant_consumptions WHERE notes = 'Legacy QA'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let id_string = id.to_string();
    for user in [&staff, &manager] {
        app.post(&format!("{url}?action=approve"))
            .acting_as(user)
            .form([("id", id_string.as_str())])
            .await
            .assert_json_path("success", false);
    }
    app.post(&format!("{url}?action=approve"))
        .acting_as(&general_affair)
        .form([("id", id_string.as_str())])
        .await
        .assert_json_path("success", true);
    let fields = [
        ("id", id_string.as_str()),
        ("restaurant_id", restaurant.as_str()),
        ("delivery_date", "2026-12-18"),
        ("delivery_time", "11:30"),
        ("packet_count", "2"),
        ("notes", "Legacy updated"),
    ];
    app.post(&format!("{url}?action=update"))
        .acting_as(&manager)
        .form(fields)
        .await
        .assert_json_path("success", false);
    app.post(&format!("{url}?action=update"))
        .acting_as(&general_affair)
        .form(fields)
        .await
        .assert_json_path("success", true);
    app.assert_database_has(
        "restaurant_consumptions",
        json!({ "id": id, "status": "approved", "packet_count": 2 }),
    )
    .await;
    app.post(&format!("{url}?action=paid"))
        .acting_as(&general_affair)
        .form([("id", id_string.as_str())])
        .await
        .assert_json_path("success", true);
    app.post(&format!("{url}?action=update"))
        .acting_as(&director)
        .form(fields)
        .await
        .assert_json_path("success", false);
    app.post(&format!("{url}?action=delete"))
        .acting_as(&general_affair)
        .form([("id", id_string.as_str())])
        .await
        .assert_json_path("success", false);
    app.post(&format!("{url}?action=delete"))
        .acting_as(&director)
        .form([("id", id_string.as_str())])
        .await
        .assert_json_path("success", true);
    app.assert_database_missing("restaurant_consumptions", json!({ "id": id }))
        .await;
    Ok(())
}

async fn create_user(full_name: &str, role: &str) -> laravel::Result<UserRh> {
    create!(UserRh {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code: "roxwood"
    })
    .await
}
