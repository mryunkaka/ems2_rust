use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn restaurant_settings_validate_and_update_prices(app: Application) -> laravel::Result<()> {
    let manager = create_user("Restaurant QA Director", "Director").await?;
    let staff = create_user("Restaurant QA Staff", "Staff").await?;
    let denied_manager = create_user("Restaurant QA Manager", "Manager").await?;
    let input = json!({ "restaurant_name": "Restoran QA", "price_per_packet": "400.50",
        "tax_percentage": "5.25", "is_active": true });
    app.get("/dashboard/restaurant-settings")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/restaurant-settings")
        .acting_as(&denied_manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post("/dashboard/restaurant-settings")
        .acting_as(&staff)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/restaurant-settings")
        .acting_as(&manager)
        .json(input.clone())
        .await
        .assert_redirect();
    let row = laravel::db::query!("SELECT id FROM restaurant_settings WHERE restaurant_name = 'Restoran QA'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    app.post("/dashboard/restaurant-settings")
        .acting_as(&manager)
        .json(input)
        .await
        .assert_status(422);
    let url = format!("/dashboard/restaurant-settings/{id}/update");
    app.post(&url)
        .acting_as(&manager)
        .json(json!({ "restaurant_name": "Restoran QA",
        "price_per_packet": "500", "tax_percentage": "101", "is_active": false }))
        .await
        .assert_status(422);
    app.post(&url)
        .acting_as(&manager)
        .json(json!({ "restaurant_name": "Restoran QA",
        "price_per_packet": "500", "tax_percentage": "6", "is_active": false }))
        .await
        .assert_redirect();
    app.assert_database_has("restaurant_settings", json!({ "id": id, "is_active": 0 }))
        .await;
    app.get("/dashboard/restaurant-settings")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("RestaurantSettings")
        .has("restaurants");
    Ok(())
}

#[laravel::test]
async fn restaurant_legacy_actions_preserve_linked_consumptions(app: Application) -> laravel::Result<()> {
    let director = create_user("Restaurant Legacy Director", "Director").await?;
    let staff = create_user("Restaurant Legacy Staff", "Staff").await?;
    let path = "/dashboard/restaurant_settings_action.php";
    let fields = [
        ("restaurant_name", "QA Legacy Restaurant"),
        ("price_per_packet", "400.50"),
        ("tax_percentage", "5.25"),
        ("is_active", "1"),
    ];
    app.post(&format!("{path}?action=create"))
        .acting_as(&staff)
        .form(fields)
        .await
        .assert_forbidden();
    app.post(&format!("{path}?action=create"))
        .acting_as(&director)
        .form(fields)
        .await
        .assert_redirect();
    app.post(&format!("{path}?action=create"))
        .acting_as(&director)
        .form([
            ("restaurant_name", "QA Legacy Restaurant"),
            ("price_per_packet", "450"),
            ("tax_percentage", "6"),
            ("is_active", "1"),
        ])
        .await
        .assert_redirect();
    let id = laravel::db::query!("SELECT id FROM restaurant_settings WHERE restaurant_name='QA Legacy Restaurant'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
    let id_text = id.to_string();
    app.post(&format!("{path}?action=toggle"))
        .acting_as(&director)
        .form([("id", id_text.as_str()), ("is_active", "0")])
        .await
        .assert_json_path("success", true);
    app.assert_database_has("restaurant_settings", json!({"id":id,"is_active":0}))
        .await;
    laravel::db::query!("INSERT INTO restaurant_consumptions (consumption_code,restaurant_id,restaurant_name,recipient_user_id,recipient_name,delivery_date,delivery_time,created_by) VALUES ('QA-LINKED',{id},'QA Legacy Restaurant',{director.id},'QA Director','2026-12-17','12:00',{director.id})")
        .statement().await?;
    app.post(&format!("{path}?action=delete"))
        .acting_as(&director)
        .form([("id", id_text.as_str())])
        .await
        .assert_json_path("success", false);
    app.assert_database_has("restaurant_settings", json!({"id":id})).await;
    app.post(&format!("/dashboard/restaurant-settings/{id}/delete"))
        .acting_as(&director)
        .json(json!({}))
        .await
        .assert_status(422);
    Ok(())
}

async fn create_user(full_name: &str, role: &str) -> laravel::Result<UserRh> {
    create!(UserRh in "General Affair" {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code: "roxwood"
    })
    .await
}
