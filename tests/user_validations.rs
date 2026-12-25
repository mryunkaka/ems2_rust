use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn user_validation_is_scoped_and_audited(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Validation QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let pending = create!(UserRh {
        full_name: "Validation QA Pending",
        password: "qa-pin",
        is_active: 1,
        is_verified: 0,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Validation QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Validation QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 0,
        role: "Staff",
        unit_code: "other"
    })
    .await?;
    app.get("/dashboard/user-validations")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/user-validations")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/user-validations")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UserValidations");
    let url = format!("/dashboard/user-validations/{}", pending.id);
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"approve"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":pending.id,"is_verified":1,"is_active":1}))
        .await;
    app.assert_database_has(
        "account_update_logs",
        json!({"target_user_id":pending.id,"editor_user_id":director.id,"action_type":"approve"}),
    )
    .await;
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"reject"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":pending.id,"is_verified":0,"is_active":0}))
        .await;
    app.post(&format!("/dashboard/user-validations/{}", other.id))
        .acting_as(&director)
        .json(json!({"action":"approve"}))
        .await
        .assert_status(422);
    app.post(&format!("/dashboard/user-validations/{}", director.id))
        .acting_as(&director)
        .json(json!({"action":"reject"}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn legacy_validation_requires_confirmation_before_changing_accounts(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Legacy Validation Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let pending = create!(UserRh {
        full_name: "Legacy Validation Pending",
        password: "qa-pin",
        is_active: 0,
        is_verified: 0,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy Validation Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let route = format!("/dashboard/validasi_action.php?id={}&act=approve", pending.id);
    app.get(&route).await.assert_redirect_to("/login");
    app.get(&route)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&route).acting_as(&manager).await.assert_redirect_to(&format!(
        "/dashboard/user-validations?confirm_id={}&action=approve",
        pending.id
    ));
    app.assert_database_has("user_rh", json!({"id":pending.id,"is_verified":0,"is_active":0}))
        .await;
    app.get(&format!(
        "/dashboard/user-validations?confirm_id={}&action=approve",
        pending.id
    ))
    .acting_as(&manager)
    .await
    .assert_ok()
    .assert_inertia()
    .component("UserValidations");
    app.post(&format!("/dashboard/user-validations/{}", pending.id))
        .acting_as(&manager)
        .json(json!({"action":"approve"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":pending.id,"is_verified":1,"is_active":1}))
        .await;
    Ok(())
}

#[laravel::test]
async fn validation_unit_selection_and_approval_respect_account_permission(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let director = create!(UserRh in "Human Resource" {
        full_name: "Validation Unit Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let pending = create!(UserRh {
        full_name: "Validation Alta Pending",
        password: "qa-pin",
        is_active: 0,
        is_verified: 0,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET resign_reason='QA previous',resigned_by={director.id},resigned_at=CURRENT_TIMESTAMP WHERE id={pending.id}")
        .statement().await?;
    let url = format!("/dashboard/user-validations/{}", pending.id);
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"approve","unit":"alta"}))
        .await
        .assert_status(422);
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard/user-validations?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true);
    app.get(&format!(
        "/dashboard/validasi_action.php?id={}&act=approve&unit=alta",
        pending.id
    ))
    .acting_as(&director)
    .await
    .assert_redirect_to(&format!(
        "/dashboard/user-validations?confirm_id={}&action=approve&unit=alta",
        pending.id
    ));
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"approve","unit":"alta"}))
        .await
        .assert_redirect_to("/dashboard/user-validations?unit=alta");
    app.assert_database_has(
        "user_rh",
        json!({"id":pending.id,"is_verified":1,"is_active":1,
        "resign_reason":null,"resigned_by":null,"resigned_at":null}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn validation_sync_only_reactivates_verified_non_resigned_accounts_in_unit(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db;
    let director = create!(UserRh in "Human Resource" {
        full_name: "Validation Sync Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let eligible = create!(UserRh {
        full_name: "Validation Sync Eligible",
        password: "qa-pin",
        is_active: 0,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let resigned = create!(UserRh {
        full_name: "Validation Sync Resigned",
        password: "qa-pin",
        is_active: 0,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let pending = create!(UserRh {
        full_name: "Validation Sync Pending",
        password: "qa-pin",
        is_active: 0,
        is_verified: 0,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Validation Sync Other",
        password: "qa-pin",
        is_active: 0,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET resign_reason='QA resignation' WHERE id={resigned.id}")
        .statement()
        .await?;
    app.get("/dashboard/user-validations?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok();
    for (id, active) in [(eligible.id, 1), (resigned.id, 0), (pending.id, 0), (other.id, 0)] {
        app.assert_database_has("user_rh", json!({"id":id,"is_active":active}))
            .await;
    }
    Ok(())
}
