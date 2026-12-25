use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn combined_ems_regulations_preserve_access_and_return_to_the_combined_page(
    app: Application,
) -> laravel::Result<()> {
    let manager = create_user("Combined Regulation Manager", "Manager").await?;
    let staff = create_user("Combined Regulation Staff", "Staff").await?;
    app.get("/dashboard/ems-regulations").await.assert_redirect_to("/login");
    app.get("/dashboard/ems-regulations")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/regulasi.php")
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/ems-regulations");
    app.get("/dashboard/ems-regulations?unit=roxwood")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("EmsRegulations")
        .has("packages")
        .has("regulations");
    app.post("/dashboard/pharmacy-packages")
        .acting_as(&manager)
        .json(json!({ "name": "Combined QA", "bandage_qty": 1, "ifaks_qty": 2,
            "painkiller_qty": 3, "price": 100, "unit": "roxwood", "return_to": "ems-regulations" }))
        .await
        .assert_redirect_to("/dashboard/ems-regulations?unit=roxwood");
    app.post("/dashboard/medical-regulations")
        .acting_as(&manager)
        .json(json!({ "category": "Combined", "name": "QA", "cash_amount": 100,
            "cash_max_amount": 0, "billing_amount": 0, "billing_max_amount": 0,
            "is_active": true, "return_to": "ems-regulations", "return_unit": "roxwood" }))
        .await
        .assert_redirect_to("/dashboard/ems-regulations?unit=roxwood");
    app.assert_database_has("packages", json!({ "name": "Combined QA", "price": 100 }))
        .await;
    app.assert_database_has("medical_regulations", json!({ "code": "COMBINED_QA" }))
        .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_packages_are_scoped_and_editable(app: Application) -> laravel::Result<()> {
    let manager = create_user("Regulation Manager", "Manager").await?;
    let staff = create_user("Regulation Staff", "Staff").await?;
    let package = json!({ "name": "PAKET QA", "bandage_qty": 15, "ifaks_qty": 5,
        "painkiller_qty": 5, "price": 2000, "unit": "roxwood" });

    app.get("/dashboard/pharmacy-packages")
        .await
        .assert_redirect_to("/login");
    app.post("/dashboard/pharmacy-packages")
        .acting_as(&staff)
        .json(package.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/pharmacy-packages")
        .acting_as(&manager)
        .json(package)
        .await
        .assert_redirect();
    let row = db::query!(r#"SELECT id FROM packages WHERE name = 'PAKET QA' AND unit_code = 'roxwood'"#)
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    app.post(&format!("/dashboard/pharmacy-packages/{id}/update"))
        .acting_as(&manager)
        .json(json!({ "name": "PAKET QA", "bandage_qty": 15, "ifaks_qty": 5,
            "painkiller_qty": 5, "price": 2500, "unit": "roxwood" }))
        .await
        .assert_redirect();
    app.assert_database_has("packages", json!({ "id": id, "price": 2500 }))
        .await;
    app.post(&format!("/dashboard/pharmacy-packages/{id}/update"))
        .acting_as(&manager)
        .json(json!({ "name": "PAKET QA", "bandage_qty": 15, "ifaks_qty": 5,
            "painkiller_qty": 5, "price": 1, "unit": "alta" }))
        .await
        .assert_forbidden();
    app.get("/dashboard/pharmacy-packages")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PharmacyPackages")
        .has("packages");
    Ok(())
}

#[laravel::test]
async fn medical_regulations_derive_prices_and_reject_duplicate_codes(app: Application) -> laravel::Result<()> {
    let manager = create_user("Medical Regulation Manager", "Manager").await?;
    let input = json!({ "category": "QA", "name": "Pemeriksaan", "location": "IGD",
        "cash_amount": 100, "cash_max_amount": 150, "billing_amount": 200,
        "billing_max_amount": 250, "duration_minutes": 30, "notes": "QA", "is_active": true });
    app.post("/dashboard/medical-regulations")
        .acting_as(&manager)
        .json(input.clone())
        .await
        .assert_redirect();
    let row = db::query!(r#"SELECT id FROM medical_regulations WHERE code = 'QA_PEMERIKSAAN_IGD'"#)
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    app.assert_database_has(
        "medical_regulations",
        json!({ "id": id, "price_type": "RANGE",
        "price_min": 300, "price_max": 400, "payment_type": "BILLING" }),
    )
    .await;
    app.post(&format!("/dashboard/medical-regulations/{id}/update"))
        .acting_as(&manager)
        .json(json!({ "category": "QA", "name": "Pemeriksaan", "location": "IGD",
            "cash_amount": 100, "cash_max_amount": 0, "billing_amount": 0, "billing_max_amount": 0,
            "duration_minutes": null, "notes": null, "is_active": false }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_regulations",
        json!({ "id": id, "price_type": "FIXED",
        "price_min": 100, "price_max": 0, "is_active": 0 }),
    )
    .await;
    app.post("/dashboard/medical-regulations")
        .acting_as(&manager)
        .json(input)
        .await
        .assert_status(422);
    app.get("/dashboard/medical-regulations")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRegulations")
        .has("regulations");
    Ok(())
}

async fn create_user(full_name: &str, role: &str) -> laravel::Result<UserRh> {
    create!(UserRh {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code: "roxwood",
    })
    .await
}

#[laravel::test]
async fn regulation_access_and_custom_codes_follow_source_rules(app: Application) -> laravel::Result<()> {
    let staff = create_user("Regulation Staff Access", "Staff").await?;
    let member = create_user("Regulation Nonstaff", "Probation Manager").await?;
    let trainee = create_user("Regulation Trainee", "Manager").await?;
    let leave = create_user("Regulation Leave", "Manager").await?;
    let trainee_id = trainee.id as i32;
    let leave_id = leave.id as i32;
    db::query!("UPDATE user_rh SET position='trainee' WHERE id={trainee_id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET cuti_status='active', cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 1, cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 1 WHERE id={leave_id}").statement().await?;
    for path in ["/dashboard/medical-regulations", "/dashboard/pharmacy-packages"] {
        app.get(path)
            .acting_as(&staff)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
        app.get(path)
            .acting_as(&leave)
            .await
            .assert_redirect_to("/dashboard/leave-requests");
        app.get(path).acting_as(&member).await.assert_ok();
    }
    app.get("/dashboard/pharmacy-packages")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let input = json!({ "category": "QA", "code": "CUSTOM_123", "name": "Custom regulation",
        "cash_amount": 100, "cash_max_amount": 0, "billing_amount": 200,
        "billing_max_amount": 300, "is_active": true });
    app.post("/dashboard/medical-regulations")
        .acting_as(&member)
        .json(input)
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_regulations",
        json!({ "code": "CUSTOM_123",
        "price_min": 300, "price_max": 400, "cash_max_amount": 100 }),
    )
    .await;
    app.post("/dashboard/medical-regulations")
        .acting_as(&member)
        .json(json!({ "category": "QA", "code": "bad code!", "name": "Invalid",
            "cash_amount": 0, "cash_max_amount": 0, "billing_amount": 0,
            "billing_max_amount": 0, "is_active": true }))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_regulation_forms_create_and_update_with_scoped_permissions(app: Application) -> laravel::Result<()> {
    let manager = create_user("Legacy Regulation Manager", "Manager").await?;
    let staff = create_user("Legacy Regulation Staff", "Staff").await?;
    let package_form = [
        ("action", "create_package"),
        ("name", "Legacy QA Package"),
        ("bandage_qty", "15"),
        ("ifaks_qty", "5"),
        ("painkiller_qty", "5"),
        ("price", "2000"),
    ];
    let pharmacy = "/dashboard/regulasi_farmasi.php";
    app.post(pharmacy).form(package_form).await.assert_redirect_to("/login");
    app.post(pharmacy)
        .acting_as(&staff)
        .form(package_form)
        .await
        .assert_forbidden();
    app.post(pharmacy)
        .acting_as(&manager)
        .form(package_form)
        .await
        .assert_json_fragment(json!({"success":true,"item":{"name":"Legacy QA Package","price":2000}}));
    let row = db::query!("SELECT id FROM packages WHERE name='Legacy QA Package' AND unit_code='roxwood'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let id_string = id.to_string();
    app.post("/dashboard/regulasi.php")
        .acting_as(&manager)
        .form([
            ("action", "update_package"),
            ("id", id_string.as_str()),
            ("name", "Legacy QA Updated"),
            ("bandage_qty", "1"),
            ("ifaks_qty", "2"),
            ("painkiller_qty", "3"),
            ("price", "2500"),
        ])
        .await
        .assert_json_fragment(json!({"success":true}));
    app.assert_database_has("packages", json!({"id":id,"name":"Legacy QA Updated","price":2500}))
        .await;

    app.post("/dashboard/regulasi_medis.php")
        .acting_as(&manager)
        .form([
            ("action", "create_regulation"),
            ("category", "Legacy QA"),
            ("code", "LEGACY_QA_REG"),
            ("name", "Test"),
            ("cash_amount", "100"),
            ("cash_max_amount", "150"),
            ("billing_amount", "200"),
            ("billing_max_amount", "250"),
            ("is_active", "on"),
            ("duration_minutes", "30"),
        ])
        .await
        .assert_json_fragment(json!({"success":true,"item":{"code":"LEGACY_QA_REG","price_min":300,"price_max":400}}));
    let row = db::query!("SELECT id FROM medical_regulations WHERE code='LEGACY_QA_REG'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let id_string = id.to_string();
    app.post("/dashboard/regulasi_medis.php")
        .acting_as(&manager)
        .form([
            ("action", "update_regulation"),
            ("id", id_string.as_str()),
            ("category", "Legacy QA"),
            ("name", "Test Updated"),
            ("cash_amount", "120"),
            ("billing_amount", "0"),
        ])
        .await
        .assert_json_fragment(json!({"success":true}));
    app.assert_database_has(
        "medical_regulations",
        json!({"id":id,"name":"Test Updated","price_min":120,"is_active":0}),
    )
    .await;
    app.post("/dashboard/regulasi.php")
        .acting_as(&manager)
        .form([
            ("action", "update_regulation"),
            ("id", id_string.as_str()),
            ("category", "Legacy QA"),
            ("name", "Combined Updated"),
            ("price_type", "FIXED"),
            ("price_min", "130"),
            ("price_max", "0"),
            ("payment_type", "CASH"),
            ("is_active", "on"),
        ])
        .await
        .assert_json_fragment(json!({"success":true}));
    app.assert_database_has(
        "medical_regulations",
        json!({"id":id,"name":"Combined Updated","price_min":130,"is_active":1}),
    )
    .await;
    Ok(())
}
