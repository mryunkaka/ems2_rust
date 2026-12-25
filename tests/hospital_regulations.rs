use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn hospital_regulations_show_active_rates_and_roxwood_packages(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Hospital Regulations QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO packages (name, bandage_qty, ifaks_qty, painkiller_qty, price, unit_code)
       VALUES ('QA Package', 1, 2, 3, 400, 'roxwood'), ('Other Package', 1, 2, 3, 400, 'alta')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/hospital-regulations")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/hospital-regulations")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("HospitalRegulations")
        .has("rates")
        .equals("packages.0.name", "QA Package");
    Ok(())
}

#[laravel::test]
async fn hospital_regulations_select_packages_by_authorized_unit(app: Application) -> laravel::Result<()> {
    let alta = create!(UserRh {
        full_name: "Regulations Alta QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let director = create!(UserRh {
        full_name: "Regulations Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/hospital-regulations?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false);
    let director_id = director.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director_id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO packages (name, bandage_qty, ifaks_qty, painkiller_qty, price, unit_code)
           VALUES ('Roxwood QA', 1, 2, 3, 400, 'roxwood'), ('Alta QA', 1, 2, 3, 400, 'alta')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/hospital-regulations?unit=roxwood")
        .acting_as(&alta)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("packages.0.name", "Alta QA");
    app.get("/dashboard/hospital-regulations?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("can_choose_unit", true)
        .equals("packages.0.name", "Alta QA");
    Ok(())
}
