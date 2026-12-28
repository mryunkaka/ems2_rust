use app::http::handlers::pharmacy_summary::{MdtProfile, save_consumer_profile};
use app::models::UserRh;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn pharmacy_unit_selection_follows_account_permission(app: Application) -> laravel::Result<()> {
    let user = make_user("Programmer Roxwood", "Director").await?;
    app.get("/dashboard/pharmacy-summary?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false)
        .equals("can_operate_unit", true);
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={user.id}")
        .statement()
        .await?;
    let user = UserRh::find_or_fail(user.id).await?;
    app.get("/dashboard/pharmacy-summary?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true)
        .equals("can_operate_unit", false);
    app.post("/dashboard/pharmacy-summary/status?unit=alta")
        .acting_as(&user)
        .json(json!({"status":"online"}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn pharmacy_manager_stays_in_own_unit_despite_legacy_flag(app: Application) -> laravel::Result<()> {
    let manager = make_user("QA Cross Unit Manager", "Manager").await?;
    let medic = make_user("QA Other Unit Medic", "Staff").await?;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={manager.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET unit_code='alta' WHERE id={medic.id}")
        .statement()
        .await?;
    let manager = UserRh::find_or_fail(manager.id).await?;
    app.get("/dashboard/pharmacy-summary?unit=alta")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_operate_unit", true)
        .equals("online_medics.can_manage_settings", true);
    app.post("/dashboard/pharmacy-summary/settings?unit=alta")
        .acting_as(&manager)
        .json(json!({"max_online_medics":1,"max_duty_minutes":0,"auto_offline_minutes":5,"cooldown_minutes":0}))
        .await
        .assert_forbidden();
    app.post(&format!(
        "/dashboard/pharmacy-summary/{}/force-offline?unit=alta",
        medic.id
    ))
    .acting_as(&manager)
    .json(json!({"reason":"QA cross unit"}))
    .await
    .assert_forbidden();
    app.get("/dashboard/pharmacy-summary/presence?unit=roxwood")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_json_path("can_manage_settings", true);
    Ok(())
}

#[laravel::test]
async fn pharmacy_page_records_visit_only_after_access_is_granted(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Pharmacy Visit", "Staff").await?;
    let trainee = make_user("QA Pharmacy Visit Trainee", "Staff").await?;
    db::query!("UPDATE user_rh SET position='Trainee',last_farmasi_web_login_at=NULL WHERE id={trainee.id}")
        .statement()
        .await?;
    app.get("/dashboard/pharmacy-summary")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    let denied = db::query!("SELECT id FROM user_rh WHERE id={trainee.id} AND last_farmasi_web_login_at IS NULL")
        .select_one()
        .await?;
    assert!(denied.is_some());
    app.get("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .await
        .assert_ok();
    let visited = db::query!("SELECT id FROM user_rh WHERE id={medic.id} AND last_farmasi_web_login_at IS NOT NULL")
        .select_one()
        .await?;
    assert!(visited.is_some());
    Ok(())
}

#[laravel::test]
async fn pharmacy_rejects_recent_session_transactions_and_allows_expired_cooldown(
    app: Application,
) -> laravel::Result<()> {
    let medic = make_user("QA Cooldown Medic", "Staff").await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('COOLDOWNQA1','QA Cooldown')")
        .statement()
        .await?;
    let package = create_bundle_package().await?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let input = json!({"consumer_name":"COOLDOWNQA1","package_mode":"bundle","package_main":package});
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .with_session(json!({"pharmacy_last_transaction_at":now}))
        .json(input.clone())
        .await
        .assert_status(422);
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .with_session(json!({"pharmacy_last_transaction_at":now-11}))
        .json(input)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary")
        .assert_session_present("pharmacy_last_transaction_at");
    app.assert_database_has("sales", json!({"consumer_name":"COOLDOWNQA1"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_rejects_trainees_even_with_direct_urls(app: Application) -> laravel::Result<()> {
    let trainee = make_user("QA Pharmacy Trainee", "Staff").await?;
    let id = trainee.id as i32;
    db::query!("UPDATE user_rh SET position = 'Trainee' WHERE id = {id}")
        .statement()
        .await?;
    app.get("/dashboard/pharmacy-summary")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    db::query!("UPDATE user_rh SET position = 'Training' WHERE id = {id}")
        .statement()
        .await?;
    app.get("/dashboard/pharmacy-summary")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get("/dashboard/pharmacy-summary/export?show_all=1")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get("/actions/export_rekap_farmasi.php?export=all")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get("/dashboard/pharmacy-summary/buyers?query=ABC")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&trainee)
        .form([
            ("consumer_name", "QA123456"),
            ("package_mode", "bundle"),
            ("package_main", "1"),
        ])
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test]
async fn pharmacy_history_defaults_to_current_medic_and_can_show_all(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA History Medic", "Staff").await?;
    let other = make_user("QA Other Medic", "Staff").await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('HISTORYQA1','QA History')")
        .statement()
        .await?;
    let package = create_bundle_package().await?.to_string();
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "HISTORYQA1"),
            ("package_mode", "bundle"),
            ("package_main", package.as_str()),
        ])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    let other_id = other.id as i32;
    let other_name = other.full_name;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,
        package_id,package_name,price,original_price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
        SELECT 'HISTORYQA2',{other_name},{other_id},medic_jabatan,unit_code,package_id,package_name,
          price,original_price,qty_bandage,qty_ifaks,qty_painkiller,
          md5(random()::text || clock_timestamp()::text) || md5(random()::text || clock_timestamp()::text),created_at
        FROM sales WHERE consumer_name='HISTORYQA1' ORDER BY id DESC LIMIT 1"#
    )
    .statement()
    .await?;
    app.get("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .has("transactions.0")
        .missing("transactions.1");
    app.get("/dashboard/pharmacy-summary?show_all=1")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .has("transactions.0")
        .has("transactions.1")
        .missing("transactions.2");
    app.get("/dashboard/pharmacy-summary/export")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/pharmacy-summary/export?show_all=1&range=today")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_download("rekap-farmasi.xlsx");
    app.get("/actions/export_rekap_farmasi.php?export=medic&range=today")
        .await
        .assert_redirect_to("/login");
    let own = app
        .get("/actions/export_rekap_farmasi.php?export=medic&range=today")
        .acting_as(&medic)
        .await;
    own.assert_ok();
    assert!(own.text().contains("HISTORYQA1"));
    assert!(!own.text().contains("HISTORYQA2"));
    let all = app
        .get("/actions/export_rekap_farmasi.php?export=all&range=today")
        .acting_as(&medic)
        .await;
    all.assert_ok();
    assert!(all.text().contains("HISTORYQA1"));
    assert!(all.text().contains("HISTORYQA2"));
    let all_by_flag = app
        .get("/actions/export_rekap_farmasi.php?export=medic&show_all=1&range=today")
        .acting_as(&medic)
        .await;
    all_by_flag.assert_ok();
    assert!(all_by_flag.text().contains("HISTORYQA2"));
    Ok(())
}

#[laravel::test]
async fn pharmacy_quantity_limits_require_confirmation(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Limit Medic", "Staff").await?;
    db::query!(
        "INSERT INTO consumer_profiles (citizen_id,name) VALUES ('LIMITQA123','QA Limit'),('LIMITQA124','QA Limit Two')"
    )
    .statement()
    .await?;
    let oversized = create_package("PAKET A LIMIT QA", 31, 11, 11, 2000).await?;
    let normal = create_bundle_package().await?;
    let input = json!({"consumer_name":"LIMITQA123", "package_mode":"bundle", "package_main":oversized});
    app.post("/dashboard/pharmacy-summary")
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(input.clone())
        .await
        .assert_status(422)
        .assert_json_path_where("errors.package_mode.0", |message: String| {
            message.contains("Bandage 31/30")
        });
    app.post("/dashboard/pharmacy-summary").acting_as(&medic)
        .json(json!({"consumer_name":"LIMITQA123", "package_mode":"bundle", "package_main":oversized, "confirm_over_limit":true}))
        .await.assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({"consumer_name":"LIMITQA123", "qty_bandage":31, "qty_ifaks":11, "qty_painkiller":11}),
    )
    .await;
    app.post("/dashboard/pharmacy-summary").from("/dashboard/pharmacy-summary").acting_as(&medic)
        .json(json!({"consumer_name":"LIMITQA123", "package_mode":"bundle", "package_main":oversized, "confirm_over_limit":true}))
        .await.assert_status(422);
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(json!({"consumer_name":"LIMITQA124", "package_mode":"bundle", "package_main":normal}))
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    let sale = db::query!("SELECT id FROM sales WHERE consumer_name = 'LIMITQA124' ORDER BY id DESC LIMIT 1")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = sale.try_get("id")?;
    let path = format!("/dashboard/pharmacy-summary/{id}/update");
    app.post(&path).from("/dashboard/pharmacy-summary").acting_as(&medic)
        .json(json!({"consumer_name":"LIMITQA124", "package_mode":"bundle", "package_main":oversized, "reason":"Koreksi paket QA"}))
        .await.assert_status(422);
    app.post(&path).acting_as(&medic)
        .json(json!({"consumer_name":"LIMITQA124", "package_mode":"bundle", "package_main":oversized, "reason":"Koreksi paket QA", "confirm_over_limit":true}))
        .await.assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has("sales", json!({"id":id, "qty_bandage":31}))
        .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_transactions_enforce_daily_limit_and_audit_changes(app: Application) -> laravel::Result<()> {
    app.get("/dashboard/pharmacy-summary")
        .await
        .assert_redirect_to("/login");
    let medic = make_user("QA Farmasi Medic", "Staff").await?;
    let manager = make_user("QA Farmasi Manager", "Manager").await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('MIDNIGHT9','QA Midnight'),('CUSTOMQA9','QA Custom'),('QA9XY123','QA Original'),('QA9XY456','QA Updated'),('NEWID999','QA New')")
        .statement().await?;
    let package_id = create_bundle_package().await?;
    let bandage_id = create_package("10 BANDAGE QA", 10, 0, 0, 550).await?;
    let ifaks_id = create_package("4 IFAKS QA", 0, 4, 0, 480).await?;
    let painkiller_id = create_package("4 PAINKILLER QA", 0, 0, 4, 480).await?;
    create_yesterday_sale(package_id).await?;
    let package_id = package_id.to_string();

    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "MIDNIGHT9"),
            ("package_mode", "bundle"),
            ("package_main", package_id.as_str()),
        ])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");

    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=MIDNIGHT9")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_fragment(json!({
            "eligible": false,
            "medic_name": "QA Farmasi Medic",
            "package_name": "PAKET A QA"
        }))
        .assert_json_path_where("available_at_ms", |timestamp: i64| timestamp > 0)
        .assert_json_path_where("transaction_weekday", |day: i32| (1..=7).contains(&day));
    app.get("/dashboard/pharmacy-summary/buyers?query=MID")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "citizen_id": "MIDNIGHT9" }));
    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=NEWID999")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "eligible": true }));

    let bandage_id = bandage_id.to_string();
    let ifaks_id = ifaks_id.to_string();
    let painkiller_id = painkiller_id.to_string();
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "CUSTOMQA9"),
            ("package_mode", "custom"),
            ("package_bandage", bandage_id.as_str()),
            ("package_ifaks", ifaks_id.as_str()),
            ("package_painkiller", painkiller_id.as_str()),
        ])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({ "consumer_name": "CUSTOMQA9", "package_name": "Paket Custom", "price": 1510 }),
    )
    .await;
    let today_count = db::query!(
        r#"SELECT COUNT(*)::bigint AS count FROM sales
           WHERE consumer_name = 'MIDNIGHT9'
             AND created_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::timestamp
             AND created_at < ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + INTERVAL '1 day')::timestamp"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let today_count: i64 = today_count.try_get("count")?;
    assert_eq!(today_count, 1);

    app.post("/dashboard/pharmacy-summary")
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "MIDNIGHT9"),
            ("package_mode", "bundle"),
            ("package_main", package_id.as_str()),
        ])
        .await
        .assert_redirect_back_with_errors(&["consumer_name"]);

    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "QA9XY123"),
            ("package_mode", "bundle"),
            ("package_main", package_id.as_str()),
        ])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    let sale = db::query!(r#"SELECT id FROM sales WHERE consumer_name = 'QA9XY123' ORDER BY id DESC LIMIT 1"#)
        .select_one()
        .await?
        .or_abort(500)?;
    let sale_id: i32 = sale.try_get("id")?;
    let other_medic = make_user("QA Farmasi Other", "Staff").await?;
    app.post(&format!("/dashboard/pharmacy-summary/{sale_id}/delete"))
        .acting_as(&other_medic)
        .form([("reason", "Tidak berwenang")])
        .await
        .assert_status(403);

    app.get("/dashboard/pharmacy-summary?show_all=1")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PharmacySummary")
        .has("activities")
        .has("online_medics")
        .has("form_packages")
        .has("transactions")
        .has("transactions.0.available_at_ms")
        .has("server_now_ms");

    app.post(&format!("/dashboard/pharmacy-summary/{sale_id}/update"))
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "QA9XY456"),
            ("package_mode", "bundle"),
            ("package_main", package_id.as_str()),
            ("reason", ""),
        ])
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    app.assert_database_has("sales", json!({ "id": sale_id, "consumer_name": "QA9XY123" }))
        .await;

    app.post(&format!("/dashboard/pharmacy-summary/{sale_id}/update"))
        .acting_as(&medic)
        .form([
            ("consumer_name", "QA9XY456"),
            ("package_mode", "bundle"),
            ("package_main", package_id.as_str()),
            ("reason", "Koreksi Citizen ID"),
        ])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has("sales", json!({ "id": sale_id, "consumer_name": "QA9XY456" }))
        .await;
    app.assert_database_has(
        "user_inbox",
        json!({ "user_id": manager.id as i32, "type": "pharmacy_transaction_updated" }),
    )
    .await;
    let manager_id = manager.id as i32;
    let notification = db::query!(
        r#"SELECT id FROM user_inbox
           WHERE user_id = {manager_id} AND type = 'pharmacy_transaction_updated'
           ORDER BY id DESC LIMIT 1"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let notification_id: i32 = notification.try_get("id")?;
    app.post(&format!("/notifications/{notification_id}/read"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_inbox",
        json!({ "id": notification_id, "user_id": manager.id as i32, "is_read": 1 }),
    )
    .await;

    app.post(&format!("/dashboard/pharmacy-summary/{sale_id}/delete"))
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([("reason", "")])
        .await
        .assert_redirect_back_with_errors(&["reason"]);

    app.post(&format!("/dashboard/pharmacy-summary/{sale_id}/delete"))
        .acting_as(&medic)
        .form([("reason", "Transaksi salah input")])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_missing("sales", json!({ "id": sale_id })).await;
    app.assert_database_has(
        "user_inbox",
        json!({ "user_id": manager.id as i32, "type": "pharmacy_transaction_deleted" }),
    )
    .await;
    app.assert_database_has(
        "farmasi_activities",
        json!({ "activity_type": "delete", "medic_name": "QA Farmasi Medic" }),
    )
    .await;
    app.assert_database_has(
        "farmasi_activities",
        json!({ "activity_type": "update", "medic_name": "QA Farmasi Medic" }),
    )
    .await;

    Ok(())
}

async fn make_user(full_name: &str, role: &str) -> laravel::Result<UserRh> {
    let user = create!(UserRh {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code: "roxwood",
    })
    .await?;
    let user_id = user.id as i32;
    db::query!(
        r#"UPDATE user_rh SET position = 'Paramedic', division = 'Roxwood Hospital',
           tanggal_lahir_ic = '1998-04-28', file_kontrak_kerja = 'qa/contract.png'
           WHERE id = {user_id}"#
    )
    .statement()
    .await?;
    UserRh::find_or_fail(user.id).await
}

async fn create_bundle_package() -> laravel::Result<i32> {
    create_package("PAKET A QA", 15, 5, 5, 2000).await
}

async fn create_package(
    name: &str,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
    price: i32,
) -> laravel::Result<i32> {
    let row = db::query!(
        r#"INSERT INTO packages (name, bandage_qty, ifaks_qty, painkiller_qty, price, unit_code)
           VALUES ({name}, {bandage_qty}, {ifaks_qty}, {painkiller_qty}, {price}, 'roxwood') RETURNING id"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    row.try_get("id")
}

async fn create_yesterday_sale(package_id: i32) -> laravel::Result<()> {
    db::query!(
        r#"INSERT INTO sales
             (consumer_name, medic_name, medic_jabatan, unit_code, package_id, package_name,
              price, original_price, qty_bandage, qty_ifaks, qty_painkiller, tx_hash, created_at)
           VALUES ('MIDNIGHT9', 'QA Prior Day', 'Paramedic', 'roxwood', {package_id}, 'PAKET A QA',
                   2000, 2000, 15, 5, 5, md5(random()::text || clock_timestamp()::text) || md5(random()::text || clock_timestamp()::text),
                   (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::timestamp - INTERVAL '1 day' + INTERVAL '23 hours')"#
    )
    .statement()
    .await?;
    Ok(())
}

#[laravel::test]
async fn mdt_profile_cache_updates_name_and_preserves_missing_fields(app: Application) -> laravel::Result<()> {
    let profile = MdtProfile {
        name: Some("QA Consumer".into()),
        gender: Some("Male".into()),
        birth_date: Some("2004-10-21".into()),
        phone_number: Some("123456".into()),
        fingerprint: None,
        job: Some("Civilian".into()),
    };
    save_consumer_profile("PROFILEQA01", &profile).await?;
    app.assert_database_has(
        "consumer_profiles",
        json!({
            "citizen_id":"PROFILEQA01","name":"QA Consumer","date_of_birth":"2004-10-21","gender":"Male"
        }),
    )
    .await;
    let updated = MdtProfile {
        name: Some("Different Name".into()),
        gender: None,
        birth_date: None,
        phone_number: None,
        fingerprint: Some("QA-FINGERPRINT".into()),
        job: None,
    };
    save_consumer_profile("PROFILEQA01", &updated).await?;
    app.assert_database_has(
        "consumer_profiles",
        json!({
            "citizen_id":"PROFILEQA01","name":"Different Name","gender":"Male","fingerprint":"QA-FINGERPRINT"
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_cooperation_claims_are_free_once_per_person_and_period(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Cooperation Medic", "Staff").await?;
    let package = create_bundle_package().await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('COOPQA001','QA One'),('COOPQA002','QA Two')")
        .statement()
        .await?;
    let row = db::query!(
        "INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type,notes)
         VALUES ('roxwood','QA Institution','weekly','[claim_scope:per_person]') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let cooperation: i64 = row.try_get("id")?;
    db::query!(
        "INSERT INTO general_affair_cooperation_members (cooperation_id,citizen_id)
               VALUES ({cooperation},'COOPQA001'),({cooperation},'COOPQA002')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO general_affair_cooperation_packages (cooperation_id,package_id)
               VALUES ({cooperation},{package})"
    )
    .statement()
    .await?;

    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=COOPQA001")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_path_where("cooperation.institution_name", |name: String| name == "QA Institution");
    let input = json!({"consumer_name":"COOPQA001","package_mode":"bundle","package_main":package});
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(input.clone())
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({
            "consumer_name":"COOPQA001","price":0,"original_price":2000,
            "cooperation_discount_amount":2000,"cooperation_claimed_free":1
        }),
    )
    .await;
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(input)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({
            "consumer_name":"COOPQA001","price":2000,"cooperation_claimed_free":0
        }),
    )
    .await;
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(json!({"consumer_name":"COOPQA002","package_mode":"bundle","package_main":package}))
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({
            "consumer_name":"COOPQA002","price":0,"cooperation_claimed_free":1
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_cooperation_institution_scope_and_update_recheck_claims(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Institution Medic", "Staff").await?;
    let package = create_bundle_package().await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('INSTQA001','QA One'),('INSTQA002','QA Two')")
        .statement()
        .await?;
    let row = db::query!(
        "INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type,notes)
         VALUES ('roxwood','QA Shared','monthly','[claim_scope:per_institution]') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let cooperation: i64 = row.try_get("id")?;
    db::query!(
        "INSERT INTO general_affair_cooperation_members (cooperation_id,citizen_id)
               VALUES ({cooperation},'INSTQA001'),({cooperation},'INSTQA002')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO general_affair_cooperation_packages (cooperation_id,package_id)
               VALUES ({cooperation},{package})"
    )
    .statement()
    .await?;
    for citizen in ["INSTQA001", "INSTQA002"] {
        app.post("/dashboard/pharmacy-summary")
            .acting_as(&medic)
            .json(json!({"consumer_name":citizen,"package_mode":"bundle","package_main":package}))
            .await
            .assert_redirect_to("/dashboard/pharmacy-summary");
    }
    app.assert_database_has(
        "sales",
        json!({"consumer_name":"INSTQA002","price":2000,"cooperation_claimed_free":0}),
    )
    .await;
    let row = db::query!("SELECT id FROM sales WHERE consumer_name='INSTQA002' LIMIT 1")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let path = format!("/dashboard/pharmacy-summary/{id}/update");
    app.post(&path).acting_as(&medic)
        .json(json!({"consumer_name":"INSTQA002","package_mode":"bundle","package_main":package,"reason":"QA correction"}))
        .await.assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has("sales", json!({"id":id,"price":2000,"cooperation_claimed_free":0}))
        .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_cooperation_custom_packages_and_period_reset(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Custom Cooperation", "Staff").await?;
    let bandage = create_package("BANDAGE QA", 5, 0, 0, 500).await?;
    let ifaks = create_package("IFAKS QA", 0, 2, 0, 300).await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('CUSTOMCOOP1','QA Custom')")
        .statement()
        .await?;
    let row = db::query!(
        "INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type)
         VALUES ('roxwood','QA Daily','daily') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let cooperation: i64 = row.try_get("id")?;
    db::query!(
        "INSERT INTO general_affair_cooperation_members (cooperation_id,citizen_id)
               VALUES ({cooperation},'CUSTOMCOOP1')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO general_affair_cooperation_packages (cooperation_id,package_id)
               VALUES ({cooperation},{bandage})"
    )
    .statement()
    .await?;
    let input = json!({"consumer_name":"CUSTOMCOOP1","package_mode":"custom",
        "package_bandage":bandage,"package_ifaks":ifaks});
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(input.clone())
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({"package_id":bandage,"price":0,"cooperation_claimed_free":1}),
    )
    .await;
    app.assert_database_has(
        "sales",
        json!({"package_id":ifaks,"price":300,"cooperation_claimed_free":0}),
    )
    .await;
    db::query!("UPDATE sales SET cooperation_period_key='2000-01-01' WHERE package_id={bandage}")
        .statement()
        .await?;
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(input)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    let row = db::query!(
        "SELECT count(*)::bigint AS total FROM sales WHERE package_id={bandage} AND cooperation_claimed_free=1"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<i64>("total")?, 2);
    Ok(())
}

#[laravel::test]
async fn pharmacy_cooperation_legacy_member_endpoint_returns_period_and_claims(
    app: Application,
) -> laravel::Result<()> {
    let medic = make_user("QA Legacy Cooperation Medic", "Staff").await?;
    let package = create_bundle_package().await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('LEGACYQA01','QA Legacy')")
        .statement()
        .await?;
    let row = db::query!(
        "INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type,notes)
        VALUES ('roxwood','QA Legacy Institution','weekly','[claim_scope:per_person]') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let cooperation: i64 = row.try_get("id")?;
    db::query!(
        "INSERT INTO general_affair_cooperation_members (cooperation_id,citizen_id,member_name)
        VALUES ({cooperation},'LEGACYQA01','QA Member')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO general_affair_cooperation_packages (cooperation_id,package_id)
        VALUES ({cooperation},{package})"
    )
    .statement()
    .await?;
    let path = "/ajax/get_cooperation_member_status.php?citizen_id=LEGACYQA01";
    let viewer = make_user("QA Cooperation Viewer", "Staff").await?;
    db::query!("UPDATE user_rh SET unit_code='alta',can_view_all_units=1 WHERE id={viewer.id}")
        .statement()
        .await?;
    let viewer = UserRh::find_or_fail(viewer.id).await?;
    let session = json!({(format!("ems_active_unit_{}", viewer.id)): "roxwood"});
    app.get(path)
        .acting_as(&viewer)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json_path("is_cooperation_member", false);
    app.get(&format!("{path}&unit=alta"))
        .acting_as(&viewer)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json_path("is_cooperation_member", false);
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={viewer.id}")
        .statement()
        .await?;
    app.get(&format!("{path}&unit=roxwood"))
        .acting_as(&viewer)
        .with_session(session)
        .await
        .assert_ok()
        .assert_json_path("is_cooperation_member", false);
    let response = app.get(path).acting_as(&medic).await;
    response.assert_ok();
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(body["is_cooperation_member"], true);
    assert_eq!(body["member"]["member_name"], "QA Member");
    assert_eq!(body["member"]["period_label"], "Per Minggu");
    assert_eq!(body["member"]["claim_scope"], "per_person");
    assert_eq!(body["member"]["packages"][0]["claimed_in_period"], false);
    assert!(
        body["member"]["period_meta"]["start"]
            .as_str()
            .unwrap()
            .ends_with("00:00:00")
    );
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(json!({"consumer_name":"LEGACYQA01","package_mode":"bundle","package_main":package}))
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    let response = app.get(path).acting_as(&medic).await;
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(body["member"]["packages"][0]["claimed_in_period"], true);
    assert!(
        !body["member"]["packages"][0]["last_claim_at"]
            .as_str()
            .unwrap()
            .is_empty()
    );
    app.get("/ajax/get_cooperation_member_status.php?citizen_id=UNKNOWNQA01")
        .acting_as(&medic)
        .await
        .assert_json_path_where("is_cooperation_member", |v: bool| !v);
    Ok(())
}

#[laravel::test]
async fn editing_historical_pharmacy_transactions_checks_the_original_date(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Historical Medic", "Staff").await?;
    let package = create_bundle_package().await?;
    let medic_id = medic.id as i32;
    let rows = db::query!(r#"INSERT INTO sales
        (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,created_at)
        VALUES
        ('HISTTARGET','QA Historical Medic',{medic_id},'paramedic','roxwood',{package},'PAKET A QA',2000,
          md5(random()::text)||md5(random()::text),(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '2 days'),
        ('HISTDUPLICATE','QA Historical Medic',{medic_id},'paramedic','roxwood',{package},'PAKET A QA',2000,
          md5(random()::text)||md5(random()::text),(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '2 days'),
        ('TODAYONLY','QA Historical Medic',{medic_id},'paramedic','roxwood',{package},'PAKET A QA',2000,
          md5(random()::text)||md5(random()::text),(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)
        RETURNING id, consumer_name"#).select().await?;
    let id = rows[0].try_get::<i32>("id")?;
    let path = format!("/dashboard/pharmacy-summary/{id}/update");
    app.post(&path).acting_as(&medic)
        .json(json!({"consumer_name":"HISTDUPLICATE","package_mode":"bundle","package_main":package,"reason":"Koreksi historis QA"}))
        .await.assert_status(422);
    app.assert_database_has("sales", json!({"id":id,"consumer_name":"HISTTARGET"}))
        .await;
    app.post(&path).acting_as(&medic)
        .json(json!({"consumer_name":"TODAYONLY","package_mode":"bundle","package_main":package,"reason":"Koreksi historis QA"}))
        .await.assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has("sales", json!({"id":id,"consumer_name":"TODAYONLY"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_bulk_delete_requires_reason_and_owns_every_transaction(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Bulk Medic", "Staff").await?;
    let other = make_user("QA Bulk Other", "Staff").await?;
    let manager = make_user("QA Bulk Manager", "Manager").await?;
    let medic_id = medic.id as i32;
    let other_id = other.id as i32;
    let package_id = create_bundle_package().await?;
    let rows = db::query!(
        r#"INSERT INTO sales
             (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name,
              price, original_price, qty_bandage, qty_ifaks, qty_painkiller, tx_hash, created_at)
           SELECT 'BULKQA' || n::text, 'QA Bulk Medic', {medic_id}, 'Paramedic', 'roxwood', {package_id}, 'QA Paket',
                  2000, 2000, 15, 5, 5, md5(random()::text || clock_timestamp()::text) ||
                  md5(random()::text || clock_timestamp()::text), CURRENT_TIMESTAMP
           FROM generate_series(1, 2) n RETURNING id"#
    )
    .select()
    .await?;
    let first: i32 = rows[0].try_get("id")?;
    let second: i32 = rows[1].try_get("id")?;
    let body =
        format!("action=delete_selected&sale_ids%5B%5D={first}&sale_ids%5B%5D={second}&reason=Koreksi+transaksi");
    app.post("/dashboard/rekap_farmasi.php")
        .acting_as(&other)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body.clone())
        .await
        .assert_status(403);
    app.post("/dashboard/rekap_farmasi.php")
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("action=delete_selected&sale_ids%5B%5D={first}&reason="))
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    app.assert_database_has("sales", json!({"id": first})).await;
    app.post("/dashboard/rekap_farmasi.php")
        .acting_as(&medic)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_missing("sales", json!({"id": first})).await;
    app.assert_database_missing("sales", json!({"id": second})).await;
    app.assert_database_has(
        "farmasi_activities",
        json!({"activity_type":"delete", "medic_name":"QA Bulk Medic"}),
    )
    .await;
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":manager.id as i32, "type":"pharmacy_transaction_bulk_deleted"}),
    )
    .await;
    assert_ne!(medic_id, other_id);
    Ok(())
}

#[laravel::test]
async fn legacy_add_sale_uses_pharmacy_validation_and_audit(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Legacy Sale Medic", "Staff").await?;
    let package = create_bundle_package().await?;
    let package_text = package.to_string();
    db::query!("INSERT INTO consumer_profiles (citizen_id, name) VALUES ('LEGACYSALE1', 'QA Consumer')")
        .statement()
        .await?;
    let fields = [
        ("action", "add_sale"),
        ("tx_token", "qa-token"),
        ("consumer_name", "LEGACYSALE1"),
        ("package_main", package_text.as_str()),
        ("package_bandage", ""),
        ("package_ifaks", ""),
        ("package_painkiller", ""),
        ("force_overlimit", "0"),
    ];
    app.post("/dashboard/rekap_farmasi.php")
        .acting_as(&medic)
        .with_session(json!({"pharmacy_legacy_tx_token":"qa-token"}))
        .form(fields)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has(
        "sales",
        json!({"consumer_name":"LEGACYSALE1", "package_id":package, "medic_user_id":medic.id as i32}),
    )
    .await;
    app.assert_database_has(
        "farmasi_activities",
        json!({"activity_type":"transaction", "medic_name":"QA Legacy Sale Medic"}),
    )
    .await;
    app.post("/dashboard/rekap_farmasi.php")
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form(fields)
        .await
        .assert_redirect_back_with_errors(&["tx_token"]);
    app.post("/dashboard/rekap_farmasi.php")
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .with_session(json!({"pharmacy_legacy_tx_token":"qa-token-2"}))
        .form([
            ("action", "add_sale"),
            ("tx_token", "qa-token-2"),
            ("consumer_name", "LEGACYSALE2"),
            ("package_main", "invalid"),
        ])
        .await
        .assert_redirect_back_with_errors(&["package_main"]);
    Ok(())
}

#[laravel::test]
async fn pharmacy_summary_uses_linked_history_without_resurrecting_legacy_sales(
    app: Application,
) -> laravel::Result<()> {
    let medic = make_user("Pharmacy History QA", "Staff").await?;
    let medic_id = medic.id as i32;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('History QA',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i32>("id")?;
    let sale = db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,audit_origin,created_at)
         VALUES ('LINKEDQA','Pharmacy History QA',{medic_id},'Staff','roxwood',{package},'History QA',150,md5(random()::text)||md5(random()::text),'legacy',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
         RETURNING id,trim(tx_hash) AS hash"
    ).select_one().await?.unwrap();
    let sale_id: i32 = sale.try_get("id")?;
    let hash: String = sale.try_get("hash")?;
    db::query!(
        "INSERT INTO ems2_pharmacy_audit_sales
         (source_id,tx_hash,unit_code,source_unit_code,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
         VALUES (1,{hash},'roxwood','roxwood',{medic_id},'Pharmacy History QA','LINKEDQA','History QA',100,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                (2,'unlinked-qa','roxwood','roxwood',{medic_id},'Pharmacy History QA','UNLINKEDQA','History QA',200,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    ).statement().await?;
    db::query!("INSERT INTO ems2_pharmacy_sale_links (source_id,tx_hash,local_sale_id) VALUES (1,{hash},{sale_id})")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,audit_origin)
         VALUES ('STALEQA','Pharmacy History QA',{medic_id},'Staff','roxwood',{package},'History QA',900,md5(random()::text)||md5(random()::text),'legacy')"
    ).statement().await?;
    app.get("/dashboard/pharmacy-summary?range=today&show_all=1")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("today_summary.transaction_count", 2)
        .equals("today_summary.total_revenue", 350)
        .has("transactions.1")
        .missing("transactions.2");
    let other = make_user("Other Pharmacy QA", "Staff").await?;
    let other_id = other.id as i32;
    let other_sale = db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,created_at)
         VALUES ('OTHERQA','Other Pharmacy QA',{other_id},'Staff','roxwood',{package},'History QA',500,md5(random()::text)||md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') RETURNING id"
    ).select_one().await?.unwrap().try_get::<i32>("id")?;
    app.get("/dashboard/pharmacy-summary?range=today&show_all=1")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.transaction_count", 2)
        .equals("today_summary.transaction_count", 2)
        .has("transactions.2");
    db::query!("DELETE FROM sales WHERE id={other_sale}")
        .statement()
        .await?;
    db::query!("DELETE FROM sales WHERE id={sale_id}").statement().await?;
    app.get("/dashboard/pharmacy-summary?range=today&show_all=1")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("today_summary.transaction_count", 1)
        .equals("today_summary.total_revenue", 200)
        .equals("transactions.0.can_edit", false);
    Ok(())
}

#[laravel::test]
async fn pharmacy_grouped_items_are_updated_and_deleted_together(app: Application) -> laravel::Result<()> {
    let medic = make_user("Grouped Pharmacy QA", "Staff").await?;
    let other = make_user("Other Group Pharmacy QA", "Staff").await?;
    let medic_id = medic.id as i32;
    let package = db::query!("INSERT INTO packages (name,price,unit_code,bandage_qty,ifaks_qty,painkiller_qty) VALUES ('PAKET A',100,'roxwood',1,0,0) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let first = db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,qty_bandage,tx_hash,created_at)
         VALUES ('GROUPQA1','Grouped Pharmacy QA',{medic_id},'Staff','roxwood',{package},'Bandage',100,1,md5(random()::text)||md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                ('GROUPQA1','Grouped Pharmacy QA',{medic_id},'Staff','roxwood',{package},'IFAKS',200,0,md5(random()::text)||md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
         RETURNING id"
    ).select_one().await?.unwrap().try_get::<i32>("id")?;
    app.get("/dashboard/pharmacy-summary?range=today")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("transactions.0.price", 300)
        .has("transactions.0.sale_ids.1")
        .missing("transactions.1");
    app.post(&format!("/dashboard/pharmacy-summary/{first}/delete"))
        .acting_as(&other)
        .form([("reason", "Tidak berwenang")])
        .await
        .assert_status(403);
    app.post(&format!("/dashboard/pharmacy-summary/{first}/update")).acting_as(&medic)
        .json(json!({"consumer_name":"GROUPQA2","package_mode":"bundle","package_main":package,"reason":"Koreksi paket QA"}))
        .await.assert_redirect_to("/dashboard/pharmacy-summary");
    app.assert_database_has("sales", json!({"id":first,"consumer_name":"GROUPQA2","price":100}))
        .await;
    let remaining = db::query!("SELECT count(*)::bigint AS count FROM sales WHERE consumer_name='GROUPQA1'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("count")?;
    assert_eq!(remaining, 0);
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,created_at)
         SELECT consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,'Item tambahan',50,
                md5(random()::text)||md5(random()::text),created_at FROM sales WHERE id={first}"
    ).statement().await?;
    app.post(&format!("/dashboard/pharmacy-summary/{first}/delete"))
        .acting_as(&medic)
        .form([("reason", "Hapus paket QA")])
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    let remaining = db::query!("SELECT count(*)::bigint AS count FROM sales WHERE consumer_name='GROUPQA2'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("count")?;
    assert_eq!(remaining, 0);
    Ok(())
}

#[laravel::test]
async fn legacy_pharmacy_name_merge_is_disabled_with_json_response(app: Application) -> laravel::Result<()> {
    let medic = make_user("Legacy Merge QA", "Staff").await?;
    app.post("/dashboard/rekap_farmasi.php")
        .acting_as(&medic)
        .form([("action", "merge_consumer_names")])
        .await.assert_status(422)
        .assert_json_fragment(json!({"success":false,"message":"Fitur merge nama dinonaktifkan karena farmasi sekarang memakai Citizen ID Konsumen."}));
    Ok(())
}

#[laravel::test]
async fn legacy_pharmacy_token_is_issued_and_cannot_be_replayed(app: Application) -> laravel::Result<()> {
    let medic = make_user("Legacy Token QA", "Staff").await?;
    let page = app.get("/dashboard/pharmacy-summary").acting_as(&medic).await;
    page.assert_ok().assert_inertia().has("legacy_tx_token");
    let mut token = String::new();
    page.assert_session_where::<String>("pharmacy_legacy_tx_token", |value| {
        token = value;
        true
    });
    assert_eq!(token.len(), 64);
    let form = [
        ("action", "add_sale"),
        ("tx_token", token.as_str()),
        ("consumer_name", "TOKENQA1"),
        ("package_main", "invalid"),
    ];
    let first = app
        .post("/dashboard/rekap_farmasi.php")
        .from("/dashboard/pharmacy-summary")
        .with_cookies_from(&page)
        .acting_as(&medic)
        .form(form)
        .await;
    first.assert_redirect_back_with_errors(&["package_main"]);
    app.post("/dashboard/rekap_farmasi.php")
        .from("/dashboard/pharmacy-summary")
        .with_cookies_from(&first)
        .acting_as(&medic)
        .form(form)
        .await
        .assert_redirect_back_with_errors(&["tx_token"]);
    Ok(())
}

#[laravel::test]
async fn pharmacy_matches_formatted_historical_citizen_ids(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Formatted Pharmacy", "Staff").await?;
    let package = create_bundle_package().await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('format.qa-9','QA Formatted')")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,
             price,original_price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
           VALUES ('FORMAT- QA.9','QA Historical','Paramedic','roxwood',{package},'PAKET A QA',
             2000,2000,15,5,5,md5(random()::text)||md5(clock_timestamp()::text),
             CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=FORMATQA9")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"eligible": false, "profile_name":"QA Formatted"}));
    app.get("/dashboard/pharmacy-summary/buyers?query=FORMATQ")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"citizen_id":"FORMATQA9"}));
    app.post("/dashboard/pharmacy-summary")
        .from("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .form([
            ("consumer_name", "FORMATQA9"),
            ("package_mode", "bundle"),
            ("package_main", &package.to_string()),
        ])
        .await
        .assert_redirect_back_with_errors(&["consumer_name"]);
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&medic)
        .json(json!({"consumer_name":"FORMATQA9","package_mode":"bundle","package_main":package}))
        .await
        .assert_status(422)
        .assert_json_path_where("errors.consumer_name.0", |message: String| {
            message.contains("sudah memiliki transaksi hari ini")
        });
    db::query!(
        r#"INSERT INTO consumer_blacklist
           (unit_code, consumer_name, consumer_name_key, note, is_active, created_by, updated_by)
           VALUES ('roxwood','BLOCKQA9','block-qa.9','QA blocked',1,{medic.id},{medic.id})"#
    )
    .statement()
    .await?;
    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=BLOCKQA9")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"eligible":false,"mdt_status":"blocked","blacklist_note":"QA blocked"}));
    Ok(())
}

#[laravel::test]
async fn pharmacy_rejects_missing_mdt_even_with_review(app: Application) -> laravel::Result<()> {
    let medic = make_user("QA Missing MDT", "Staff").await?;
    let package = create_bundle_package().await?.to_string();
    db::query!("INSERT INTO consumer_mdt_checks(unit_code,citizen_id,result,checked_by)
        VALUES ('roxwood','EMPTY001','empty',{medic.id}),('roxwood','VERIFY02','verified',{medic.id})")
        .statement().await?;
    for cid in ["EMPTY001", "VERIFY02"] {
        app.get(&format!("/dashboard/pharmacy-summary/eligibility?citizen_id={cid}"))
            .acting_as(&medic).await.assert_ok()
            .assert_json_fragment(json!({"eligible":false,"mdt_status":"not_found"}));
    }
    app.post("/dashboard/pharmacy-summary").from("/dashboard/pharmacy-summary").acting_as(&medic)
        .form([("consumer_name","EMPTY001"),("package_mode","bundle"),("package_main",package.as_str()),("confirm_mdt_review","true")])
        .await.assert_redirect_back_with_errors(&["consumer_name"]);
    db::query!("INSERT INTO consumer_profiles(citizen_id,name) VALUES ('EMPTY001','QA Recovered')")
        .statement().await?;
    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=EMPTY001")
        .acting_as(&medic).await.assert_ok()
        .assert_json_fragment(json!({"eligible":true,"mdt_status":"found"}));
    Ok(())
}

#[laravel::test]
async fn pharmacy_operator_can_record_staff_lookup_once(app: Application) -> laravel::Result<()> {
    let staff = make_user("QA Pharmacy Lookup", "Staff").await?;
    let operator = make_user("Programmer Roxwood", "Director").await?;
    db::query!("UPDATE user_rh SET id=5 WHERE id={operator.id}").statement().await?;
    let operator = UserRh::find_or_fail(5).await?;
    let check = "/dashboard/consumers/missing-profiles/check";
    let data = [("unit","roxwood"),("citizen_id","QATEST09"),("result","empty")];
    app.post("/dashboard/pharmacy-summary/mdt-request").acting_as(&staff)
        .form([("unit","roxwood"),("citizen_id","QATEST09")]).await.assert_ok()
        .assert_json_fragment(json!({"ready":false}));
    app.post(check).acting_as(&staff).form(data).await.assert_status(403);
    app.post(check).acting_as(&operator).form(data).await.assert_status(409);
    app.post("/dashboard/consumers/mdt-next").acting_as(&operator).await.assert_ok()
        .assert_json_fragment(json!({"id":"QATEST09"}));
    app.post(check).acting_as(&operator).form(data).await.assert_ok();
    db::query!("UPDATE pharmacy_mdt_requests SET claimed_at=now()-interval '45 seconds' WHERE citizen_id='QATEST09'")
        .statement().await?;
    app.post("/dashboard/consumers/mdt-next").acting_as(&operator).await.assert_ok()
        .assert_json_fragment(json!({"id":null}));
    app.post("/dashboard/pharmacy-summary/mdt-request").acting_as(&staff)
        .form([("unit","roxwood"),("citizen_id","QATEST09")]).await.assert_ok()
        .assert_json_fragment(json!({"ready":true}));
    Ok(())
}
