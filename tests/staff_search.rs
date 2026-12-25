use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn staff_search_limits_are_per_account_and_endpoint(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "QA Search Limit Actor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Search Limit Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    for endpoint in [
        "/ajax/search_user_rh.php?q=Q",
        "/ajax/search_available_managers.php?q=Q",
    ] {
        for _ in 0..20 {
            app.get(endpoint).acting_as(&actor).await.assert_ok();
        }
        app.get(endpoint).acting_as(&actor).await.assert_status(429);
        app.get(endpoint).acting_as(&other).await.assert_ok();
    }
    for _ in 0..31 {
        app.get("/ajax/search_dpjp.php?q=Q").acting_as(&actor).await.assert_ok();
    }
    Ok(())
}

#[laravel::test]
async fn staff_search_respects_scope_unit_and_availability(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Search Actor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "Search Example Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Search Example Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Search Example Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "alta"
    })
    .await?;
    db::query!(
        "UPDATE user_rh SET position='general_practitioner',division='Medis' WHERE id={doctor.id} OR id={other.id}"
    )
    .statement()
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic',division='Medis' WHERE id={medic.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO training_user_availability (user_id,status) VALUES ({doctor.id},'online'),({medic.id},'online'),({other.id},'online')")
        .statement().await?;
    app.get("/ajax/search_dpjp.php?q=Search")
        .await
        .assert_redirect_to("/login");
    let response = app
        .get("/ajax/search_dpjp.php?q=Search%20Example")
        .acting_as(&actor)
        .await;
    response.assert_ok();
    let rows: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["position_label"], "Dokter Umum");
    assert_eq!(rows[1]["full_name"], "Search Example Other");
    let response = app
        .get("/ajax/search_user_rh.php?q=Search%20Example&scope=assistant")
        .acting_as(&actor)
        .await;
    response.assert_ok();
    let rows: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(rows.as_array().unwrap().len(), 3);
    let response = app
        .get("/ajax/search_available_managers.php?q=Search%20Example")
        .acting_as(&actor)
        .await;
    response.assert_ok();
    let rows: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["role"], "Director");
    db::query!("UPDATE user_rh SET position='(Co.Ast)' WHERE id={doctor.id}")
        .statement()
        .await?;
    let response = app
        .get("/ajax/search_dpjp.php?q=Search%20Example")
        .acting_as(&actor)
        .await;
    response.assert_ok();
    let rows: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["position_label"], "Co. Asst");
    let response = app
        .get("/ajax/search_user_rh.php?q=Search%20Example&scope=unknown")
        .acting_as(&actor)
        .await;
    let rows: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(rows.as_array().unwrap().len(), 3);
    let response = app
        .get("/ajax/search_user_rh.php?q=Search%20Example&scope=assistant")
        .acting_as(&actor)
        .await;
    response.assert_ok();
    let rows: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    app.get("/ajax/search_available_managers.php?q=Search&unit_code=alta")
        .acting_as(&actor)
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test]
async fn legacy_medic_search_returns_raw_positions_within_unit(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "QA Consumer Search Actor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "QA Medic Search Match",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Medic Search Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id} OR id={other.id}")
        .statement()
        .await?;
    app.get("/actions/search_medic.php?q=QA%20Medic%20Search")
        .await
        .assert_redirect_to("/login");
    app.get("/actions/search_medic.php?q=Q")
        .acting_as(&actor)
        .await
        .assert_json_path("success", false);
    let response = app
        .get("/actions/search_medic.php?q=QA%20Medic%20Search")
        .acting_as(&actor)
        .await;
    response
        .assert_json_path("success", true)
        .assert_json_count_at("medics", 1)
        .assert_json_path("medics.0.full_name", "QA Medic Search Match")
        .assert_json_path("medics.0.position", "paramedic");
    Ok(())
}
