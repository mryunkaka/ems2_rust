use app::models::UserRh;
use laravel::http::client::Attachment;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn heli_duty_requires_access_and_respects_disabled_provider(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let viewer = create_user("Heli Duty Viewer", "Manager", "roxwood").await?;
    let other = create_user("Heli Duty Other", "Manager", "alta").await?;
    let member = create_user("Heli Duty Member", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={viewer.id}")
        .statement()
        .await?;
    app.get("/ajax/sertifikat_heli_duty_hours.php")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/heli-certificates/duty")
        .acting_as(&other)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/heli-certificates/duty")
        .acting_as(&viewer)
        .await
        .assert_json(json!({"success":true,"duty_hours":{}}));
    db::query!("UPDATE user_rh SET sertifikat_heli='legacy/qa.png',citizen_id='QAHELI123',sertifikat_heli_valid_from='2026-01-01',sertifikat_heli_valid_until='2026-12-31' WHERE id={member.id}")
        .statement().await?;
    db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('medical_center',0) ON CONFLICT (control_key) DO UPDATE SET is_enabled=0")
        .statement().await?;
    app.get("/ajax/sertifikat_heli_duty_hours.php")
        .acting_as(&viewer)
        .await
        .assert_status(502)
        .assert_header("cache-control", "no-store, private")
        .assert_json(json!({"success":false,"message":"Jam duty sementara tidak tersedia."}));
    Ok(())
}

#[laravel::test]
async fn heli_certificates_can_be_managed_with_unit_permissions(app: Application) -> laravel::Result<()> {
    let manager = create_user("Heli QA Manager", "Manager", "roxwood").await?;
    let staff = create_user("Heli QA Staff", "Staff", "roxwood").await?;
    let other = create_user("Heli QA Alta", "Manager", "alta").await?;
    let member = create_user("Heli QA Member", "Staff", "roxwood").await?;
    laravel::db::query!("UPDATE user_rh SET division='General Affair' WHERE id IN ({manager.id},{staff.id})")
        .statement()
        .await?;

    app.get("/dashboard/heli-certificates")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/heli-certificates")
        .acting_as(&other)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/heli-certificates")
        .acting_as(&staff)
        .await
        .assert_ok();
    app.get("/dashboard/heli-certificates")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("HeliCertificates")
        .has("certificates");
    let _disk = laravel::storage::fake("local")?;
    let legacy = format!("storage/user_docs/user_{}-qa/sertifikat_heli_20261001.jpg", member.id);
    laravel::storage::put(&legacy, "QA").await?;
    laravel::db::query!("UPDATE user_rh SET sertifikat_heli={legacy} WHERE id={member.id}")
        .statement()
        .await?;
    let file_url = format!("/dashboard/heli-certificates/{}/file", member.id);
    app.get(&file_url).acting_as(&manager).await.assert_ok();
    laravel::storage::disk("local")?.delete(&legacy).await?;
    app.get(&file_url).acting_as(&manager).await.assert_not_found();
    let path = "legacy/qa.png";
    laravel::db::query!(r#"UPDATE user_rh SET sertifikat_heli = {path} WHERE id = {member.id}"#)
        .statement()
        .await?;
    let url = format!("/dashboard/heli-certificates/{}/update", member.id);
    let input = json!({ "valid_from": "2026-01-01", "valid_until": "2027-01-01", "delete_certificate": false });
    app.post(&url)
        .acting_as(&staff)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post(&url)
        .acting_as(&other)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post(&url).acting_as(&manager).json(input).await.assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({ "id": member.id, "sertifikat_heli": path,
        "sertifikat_heli_valid_from": "2026-01-01", "sertifikat_heli_valid_until": "2027-01-01" }),
    )
    .await;
    app.post(&url)
        .acting_as(&manager)
        .json(json!({ "valid_from": "2027-01-01",
        "valid_until": "2026-01-01", "delete_certificate": false }))
        .await
        .assert_status(422);
    app.post(&url)
        .acting_as(&manager)
        .json(json!({ "valid_from": "2026-01-01",
        "valid_until": "2027-01-01", "delete_certificate": true }))
        .await
        .assert_redirect();
    app.post("/dashboard/heli-certificates/settings")
        .acting_as(&staff)
        .json(json!({ "starts_at": "2026-12-18T09:00", "ends_at": "2026-12-19T09:00",
            "max_slots": 10, "min_position": "co_asst" }))
        .await
        .assert_forbidden();
    app.post("/dashboard/heli-certificates/settings")
        .acting_as(&manager)
        .json(json!({ "starts_at": "2026-12-18T09:00", "ends_at": "2026-12-19T09:00",
            "max_slots": 10, "min_position": "co_asst" }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "sertifikat_heli_settings",
        json!({ "max_slots": 10, "min_jabatan": "co_asst" }),
    )
    .await;
    Ok(())
}

async fn create_user(full_name: &str, role: &str, unit_code: &str) -> laravel::Result<UserRh> {
    create!(UserRh {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code
    })
    .await
}

#[laravel::test]
async fn heli_list_matches_source_visibility_and_expiry_rules(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let viewer = create_user("Heli QA Executive", "Director", "roxwood").await?;
    let active = create_user("Heli QA Active", "Staff", "alta").await?;
    let resigned = create_user("Heli QA Resigned", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={viewer.id}")
        .statement()
        .await?;
    db::query!(
        "UPDATE user_rh SET sertifikat_heli='legacy/active.png',sertifikat_heli_valid_from='2999-01-01',
        sertifikat_heli_valid_until='2999-12-31' WHERE id={active.id}"
    )
    .statement()
    .await?;
    db::query!(
        "UPDATE user_rh SET sertifikat_heli='legacy/resigned.png',is_active=0,resign_reason='QA'
        WHERE id={resigned.id}"
    )
    .statement()
    .await?;
    app.get("/dashboard/heli-certificates")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "all")
        .equals("can_manage", false)
        .equals("certificates.0.name", "Heli QA Active")
        .equals("certificates.0.valid", true);
    db::query!("UPDATE user_rh SET sertifikat_heli_valid_from='2026-10-10',
        sertifikat_heli_valid_until='2026-10-31' WHERE id={active.id}")
        .statement().await?;
    app.get("/dashboard/heli-certificates").acting_as(&viewer).await.assert_ok().assert_inertia()
        .equals("certificates.0.valid", false)
        .equals("certificates.0.disabled", false);
    app.get("/dashboard/heli-certificates?unit=roxwood")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("certificates", json!([]));
    app.post("/dashboard/heli-certificates/settings")
        .acting_as(&viewer)
        .json(json!({"starts_at":"2026-12-18T09:00","ends_at":"2026-12-19T09:00","max_slots":10}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn heli_registration_can_be_resubmitted_after_cancellation(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let user = create_user("Heli QA Registration", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET position='co_asst' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO sertifikat_heli_settings (start_datetime,end_datetime,max_slots) VALUES ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 hour',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 hour',10)")
        .statement().await?;
    let route = "/dashboard/heli-certificate-registration";
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register"}))
        .await
        .assert_redirect();
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register"}))
        .await
        .assert_status(422);
    let registration =
        db::query!("SELECT id FROM sertifikat_heli_registrations WHERE user_id={user.id} AND status='registered'")
            .select_one()
            .await?
            .or_abort(500)?;
    let id: i32 = registration.try_get("id")?;
    app.post(&format!("{route}/{id}/cancel"))
        .acting_as(&user)
        .json(json!({"cancellation_reason":"QA cancellation"}))
        .await
        .assert_redirect();
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "sertifikat_heli_registrations",
        json!({"user_id":user.id,"status":"cancelled"}),
    )
    .await;
    app.assert_database_has(
        "sertifikat_heli_registrations",
        json!({"user_id":user.id,"status":"registered"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn heli_registration_rejects_stale_period_and_returns_to_cancelled_period(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db;
    let user = create_user("Heli Period QA", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET position='co_asst' WHERE id={user.id}")
        .statement()
        .await?;
    let old = db::query!("INSERT INTO sertifikat_heli_settings (start_datetime,end_datetime,max_slots) VALUES ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '2 hours',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 hour',5) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let latest = db::query!("INSERT INTO sertifikat_heli_settings (start_datetime,end_datetime,max_slots) VALUES ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 hour',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '2 hours',5) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let route = "/dashboard/heli-certificate-registration";
    app.get(format!("{route}?period={old}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("window.is_latest", false)
        .equals("can_register", false);
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register","period_id":old}))
        .await
        .assert_status(422);
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register","period_id":latest}))
        .await
        .assert_status(422);
    let registration = db::query!("INSERT INTO sertifikat_heli_registrations (user_id,settings_id,user_name,user_jabatan,status) VALUES ({user.id},{old},'Heli Period QA','co_asst','registered') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.post(format!("{route}/{registration}/cancel"))
        .acting_as(&user)
        .json(json!({"cancellation_reason":"A"}))
        .await
        .assert_redirect_to(format!("{route}?period={old}"));
    Ok(())
}

#[laravel::test]
async fn heli_slots_follow_source_registered_status(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let user = create_user("Heli Status QA", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET position='co_asst' WHERE id={user.id}")
        .statement()
        .await?;
    let period = db::query!("INSERT INTO sertifikat_heli_settings (start_datetime,end_datetime,max_slots) VALUES ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 hour',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 hour',1) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO sertifikat_heli_registrations (user_id,settings_id,user_name,user_jabatan,status) VALUES ({user.id},{period},'Heli Status QA','co_asst','approved')")
        .statement().await?;
    let route = "/dashboard/heli-certificate-registration";
    app.get(route)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("window.registrations_count", 0)
        .equals("can_register", true);
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register"}))
        .await
        .assert_redirect();
    app.get(route)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("window.registrations_count", 1)
        .equals("can_register", false);
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_heli_actions_enforce_ownership_and_settings_access(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let manager = create_user("Heli Legacy Manager", "Manager", "roxwood").await?;
    let member = create_user("Heli Legacy Member", "Staff", "roxwood").await?;
    let other = create_user("Heli Legacy Other", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='co_asst' WHERE id IN ({member.id},{other.id})")
        .statement()
        .await?;
    let general_affair_staff = create_user("Heli Legacy General Affair", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={general_affair_staff.id}")
        .statement()
        .await?;
    let route = "/dashboard/sertifikat_heli_action.php";
    let settings = json!({"action":"save_settings","start_datetime":"2020-01-01 00:00:00",
        "end_datetime":"2099-01-01 00:00:00","max_slots":10,"min_jabatan":"co_asst"});
    app.post(route)
        .acting_as(&member)
        .json(settings.clone())
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&manager)
        .json(settings.clone())
        .await
        .assert_redirect();
    app.post(route)
        .acting_as(&general_affair_staff)
        .json(settings)
        .await
        .assert_redirect();
    app.post(route)
        .acting_as(&member)
        .json(json!({"action":"register"}))
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM sertifikat_heli_registrations WHERE user_id={member.id} AND status='registered' ORDER BY id DESC LIMIT 1")
        .select_one().await?.or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let cancel = json!({"action":"cancel_registration","registration_id":id,"cancellation_reason":"QA"});
    app.post(route)
        .acting_as(&other)
        .json(cancel.clone())
        .await
        .assert_status(422);
    app.post(route).acting_as(&member).json(cancel).await.assert_redirect();
    app.assert_database_has("sertifikat_heli_registrations", json!({"id":id,"status":"cancelled"}))
        .await;
    app.post(route)
        .acting_as(&member)
        .json(json!({"action":"register"}))
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn legacy_heli_certificate_update_handles_dates_upload_and_removal(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let manager = create_user("Heli Certificate Legacy Manager", "Manager", "roxwood").await?;
    let member = create_user("Heli Certificate Legacy Member", "Staff", "roxwood").await?;
    laravel::db::query!("UPDATE user_rh SET division='General Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let route = "/dashboard/sertifikat_heli_update_action.php";
    let id = member.id.to_string();
    let fields = [
        ("user_id", id.as_str()),
        ("sertifikat_heli_valid_from", "2026-01-01"),
        ("sertifikat_heli_valid_until", "2027-01-01"),
    ];
    app.post(route).acting_as(&member).form(fields).await.assert_forbidden();
    app.post(route)
        .acting_as(&manager)
        .attach("sertifikat_heli", Attachment::fake_image("heli.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect();
    let member_id = member.id as i32;
    let row = laravel::db::query!("SELECT sertifikat_heli FROM user_rh WHERE id={member_id}")
        .select_one()
        .await?
        .or_abort(500)?;
    let path: String = row.try_get("sertifikat_heli")?;
    assert!(path.starts_with("heli-certificates/"));
    disk.assert_exists(&path).await;
    app.assert_database_has(
        "user_rh",
        json!({"id":member.id,"sertifikat_heli_valid_until":"2027-01-01"}),
    )
    .await;
    app.post(route)
        .from("/dashboard/heli-certificates")
        .acting_as(&manager)
        .form([
            ("user_id", id.as_str()),
            ("sertifikat_heli_valid_from", "2028-01-01"),
            ("sertifikat_heli_valid_until", "2027-01-01"),
        ])
        .await
        .assert_redirect_back_with_errors(&["valid_until"]);
    app.post(route)
        .acting_as(&manager)
        .form([("user_id", id.as_str()), ("delete_certificate", "1")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":member.id,"sertifikat_heli":null,
        "sertifikat_heli_valid_from":null,"sertifikat_heli_valid_until":null}),
    )
    .await;
    disk.assert_missing(&path).await;
    Ok(())
}

#[laravel::test]
async fn heli_registration_uses_jakarta_wall_clock_for_windows_and_cancellation(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db;
    let user = create_user("Heli Jakarta Clock QA", "Staff", "roxwood").await?;
    db::query!("UPDATE user_rh SET position='co_asst' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO sertifikat_heli_settings (start_datetime,end_datetime,max_slots)
        VALUES ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '10 minutes',
                (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '10 minutes', 5)"
    )
    .statement()
    .await?;
    let route = "/dashboard/heli-certificate-registration";
    app.get(route)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("window.is_open", true)
        .equals("can_register", true);
    app.post(route)
        .acting_as(&user)
        .json(json!({"action":"register"}))
        .await
        .assert_redirect();
    let row =
        db::query!("SELECT id FROM sertifikat_heli_registrations WHERE user_id={user.id} AND status='registered'")
            .select_one()
            .await?
            .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    app.post(format!("{route}/{id}/cancel"))
        .acting_as(&user)
        .json(json!({"cancellation_reason":"QA"}))
        .await
        .assert_redirect();
    let row = db::query!("SELECT abs(extract(epoch FROM (cancelled_at - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')))) < 60 AS local_time
        FROM sertifikat_heli_registrations WHERE id={id}").select_one().await?.or_abort(500)?;
    assert!(row.try_get::<bool>("local_time")?);
    Ok(())
}

#[laravel::test]
async fn heli_deactivation_preserves_document_dates_and_account(app: Application) -> laravel::Result<()> {
    let manager = create_user("QA Heli Lead", "Vice Director", "roxwood").await?;
    let staff = create_user("QA Heli Owner", "Staff", "roxwood").await?;
    laravel::db::query!("UPDATE user_rh SET division='General Affair' WHERE id IN ({manager.id},{staff.id})")
        .statement().await?;
    let url = format!("/dashboard/heli-certificates/{}/update", staff.id);
    let disable = json!({"license_action":"disable"});
    app.post(&url).acting_as(&manager).json(disable.clone()).await.assert_not_found();
    laravel::db::query!("UPDATE user_rh SET sertifikat_heli='legacy/test.png',
        sertifikat_heli_valid_from='2026-01-01',sertifikat_heli_valid_until='2999-12-31' WHERE id={staff.id}")
        .statement().await?;
    app.post(&url).acting_as(&staff).json(disable.clone()).await.assert_forbidden();
    app.post(&url).acting_as(&manager).json(disable).await.assert_redirect();
    app.get("/dashboard/heli-certificates").acting_as(&manager).await.assert_ok().assert_inertia()
        .equals("certificates.0.disabled", true).equals("certificates.0.valid", true)
        .equals("certificates.0.active", true);
    app.assert_database_has("user_rh", json!({"id":staff.id,"sertifikat_heli":"legacy/test.png",
        "sertifikat_heli_valid_from":"2026-01-01","sertifikat_heli_valid_until":"2999-12-31"})).await;
    app.post(&url).acting_as(&manager).json(json!({"license_action":"enable"})).await.assert_redirect();
    app.get("/dashboard/heli-certificates").acting_as(&manager).await.assert_ok().assert_inertia()
        .equals("certificates.0.disabled", false).equals("certificates.0.valid", true);
    Ok(())
}
