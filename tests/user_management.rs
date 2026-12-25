use app::models::UserRh;
use laravel::OrAbort;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn user_management_follows_selected_unit_and_rechecks_access(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Unit Management QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let roxwood = create!(UserRh in "Human Resource" {
        full_name: "Roxwood Management Target",
        password: "1234",
        unit_code: "roxwood"
    })
    .await?;
    let alta = create!(UserRh in "Human Resource" {
        full_name: "Alta Management Target",
        password: "1234",
        unit_code: "alta"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET division='Executive',can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Unit Management QA","pin":"1234"}))
        .await;
    app.get("/dashboard/manage_users.php?unit=alta")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/user-management?unit=alta");
    let selected = app
        .get("/dashboard/user-management?unit=alta")
        .with_cookies_from(&login)
        .await;
    selected.assert_ok();
    app.get("/dashboard/user-management")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("accounts.0.full_name", "Alta Management Target");
    app.get(&format!("/dashboard/user-management/{}/documents/file_ktp", roxwood.id))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_not_found();
    app.post(&format!("/dashboard/user-management/{}/lifecycle", alta.id))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"action":"clear_medical_code"}))
        .await
        .assert_redirect();
    app.post(&format!("/dashboard/user-management/{}/lifecycle", roxwood.id))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"action":"clear_medical_code"}))
        .await
        .assert_not_found();
    laravel::db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard/user-management")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood");
    Ok(())
}

#[laravel::test]
async fn identity_audit_detects_conflicting_ids_and_ignores_resigned_matches(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Identity QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let first = create!(UserRh in "Human Resource" {
        full_name: "First Duplicate",
        password: "qa-pin",
        unit_code: "roxwood"
    })
    .await?;
    let second = create!(UserRh in "Human Resource" {
        full_name: "Second Duplicate",
        password: "qa-pin",
        unit_code: "roxwood"
    })
    .await?;
    let valid = create!(UserRh in "Human Resource" {
        full_name: "Valid Name",
        password: "qa-pin",
        unit_code: "roxwood"
    })
    .await?;
    let resigned = create!(UserRh in "Human Resource" {
        full_name: "Former Name",
        password: "qa-pin",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET citizen_id='DUP01' WHERE id={first.id} OR id={second.id}")
        .statement()
        .await?;
    laravel::db::query!("UPDATE user_rh SET citizen_id='GOOD01' WHERE id={valid.id}")
        .statement()
        .await?;
    laravel::db::query!("UPDATE user_rh SET citizen_id='OLD01',resigned_at=CURRENT_TIMESTAMP WHERE id={resigned.id}")
        .statement()
        .await?;
    let people = json!([
        {"name":"Conflict","staff":"DUP01"},
        {"name":"Valid Name, S. Ked","citizen":"GOOD01"},
        {"name":"Wrong Name","staff":"GOOD01"},
        {"name":"Former Name","citizen":"OLD01"}
    ])
    .to_string();
    laravel::db::query!("INSERT INTO identity_duty_audits (unit_code,people,checked_at,checked_by) VALUES ('roxwood',{people}::jsonb,CURRENT_TIMESTAMP,{director.id}::bigint)")
        .statement().await?;
    app.get("/dashboard/user-management")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("identity_findings.0.remote_name", "Conflict")
        .equals(
            "identity_findings.0.finding",
            "ID mengarah ke nama berbeda, ID warga ganda di web utama",
        )
        .equals("identity_findings.1.remote_name", "Wrong Name")
        .equals("identity_findings.2.source", "Web farmasi")
        .equals("identity_findings.2.finding", "ID warga ganda");
    Ok(())
}

#[laravel::test]
async fn identity_audit_uses_source_names_at_equal_timestamps_and_keeps_newer_local_data(
    app: Application,
) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Projection QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    for (id, local_time) in [(801, "2026-12-18 10:00:00"), (802, "2026-12-19 10:00:00")] {
        let local_name = if id == 801 { "Native Equal" } else { "Native Newer" };
        let native =
            json!({"id":id,"creator":{"name":format!("RH - {local_name}"),"staff_id":"QA-NATIVE"}}).to_string();
        let source = json!({"id":id,"creator":{"name":"RH - Source Name","staff_id":"QA-SOURCE"}}).to_string();
        let snapshot = json!({"remote_updated_at":"2026-12-18 10:00:00","record_payload_json":source}).to_string();
        let remote_id = id.to_string();
        let source_id = id as i64;
        laravel::db::query!("INSERT INTO medical_record_integrations
            (provider,hospital_code,remote_record_id,remote_updated_at,record_payload_json,payload_hash,sync_state,last_pulled_at)
            VALUES ('medical_center','roxwood',{remote_id},CAST({local_time} AS timestamp),{native},'qa','synced',CURRENT_TIMESTAMP)")
            .statement().await?;
        laravel::db::query!(
            "INSERT INTO ems2_medical_integration_source_snapshots
            (source_id,provider,hospital_code,remote_record_id,source_data)
            VALUES ({source_id},'medical_center','roxwood',{remote_id},{snapshot}::jsonb)"
        )
        .statement()
        .await?;
    }
    app.get("/dashboard/user-management")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("identity_findings.0.remote_name", "Native Newer")
        .equals("identity_findings.1.remote_name", "Source Name");
    Ok(())
}

#[laravel::test]
async fn identity_duty_audit_is_scoped_and_shows_saved_findings(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Duty Audit Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Duty Audit Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/dashboard/user-management/identity-duty-audits")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    let people = json!([{"name":"QA Duty Missing","staff":"QADUTY123"}]).to_string();
    laravel::db::query!("INSERT INTO identity_duty_audits (unit_code,people,checked_at,checked_by) VALUES ('roxwood',{people}::jsonb,CURRENT_TIMESTAMP,{director.id}::bigint)")
        .statement()
        .await?;
    app.get("/dashboard/user-management")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("identity_findings.0.source", "Data jam kerja")
        .equals("identity_findings.0.remote_name", "QA Duty Missing");
    Ok(())
}

#[laravel::test]
async fn legacy_account_forms_create_code_and_record_reactivation(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Legacy Account Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/manage_users_action.php";
    app.post(path)
        .acting_as(&director)
        .form([
            ("action", "add_user"),
            ("full_name", "Legacy Account QA"),
            ("position", "paramedic"),
            ("role", "Staff"),
            ("division", "Medis"),
            ("unit_code", "roxwood"),
            ("batch", "3"),
        ])
        .await
        .assert_redirect();
    let row = db::query!("SELECT id,kode_nomor_induk_rs FROM user_rh WHERE full_name='Legacy Account QA, A. Md Kep'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let code: String = row.try_get("kode_nomor_induk_rs")?;
    assert!(code.starts_with("RHC-"));
    let id_text = id.to_string();
    app.post(path)
        .acting_as(&director)
        .form([
            ("user_id", id_text.as_str()),
            ("full_name", "Legacy Account QA Edited"),
            ("position", "paramedic"),
            ("role", "Staff"),
            ("division", "Medis"),
            ("unit_code", "roxwood"),
            ("tanggal_masuk", "2026-01-02"),
        ])
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&director)
        .form([
            ("action", "resign"),
            ("user_id", id_text.as_str()),
            ("resign_reason", "QA resign"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":id,"is_active":0,"resign_reason":"QA resign"}))
        .await;
    app.post(path)
        .acting_as(&director)
        .form([
            ("action", "reactivate"),
            ("user_id", id_text.as_str()),
            ("reactivate_note", "QA kembali"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":id,"is_active":1,"reactivated_by":director.id,"reactivated_note":"QA kembali"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn clearing_medical_code_requires_director_and_unit_access(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Code QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Code QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Code QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET kode_nomor_induk_rs='QA-123' WHERE id={staff.id} OR id={other.id}")
        .statement()
        .await?;
    let url = format!("/dashboard/user-management/{}/lifecycle", staff.id);
    let action = json!({"action":"clear_medical_code"});
    app.post(&url)
        .acting_as(&staff)
        .json(action.clone())
        .await
        .assert_forbidden();
    app.post(format!("/dashboard/user-management/{}/lifecycle", other.id))
        .acting_as(&director)
        .json(action.clone())
        .await
        .assert_not_found();
    app.post(&url).acting_as(&director).json(action).await.assert_redirect();
    app.assert_database_has("user_rh", json!({"id":staff.id,"kode_nomor_induk_rs":null}))
        .await;
    app.assert_database_has("user_rh", json!({"id":other.id,"kode_nomor_induk_rs":"QA-123"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn document_verification_matches_ems2_and_invalidates_after_changes(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Document QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let target = create!(UserRh {
        full_name: "Document QA Target",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET file_kontrak_kerja=NULL WHERE id={target.id}")
        .statement()
        .await?;
    let url = format!("/dashboard/user-management/{}/lifecycle", target.id);
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"verify_documents"}))
        .await
        .assert_status(422);
    app.assert_database_has("user_rh", json!({"id":target.id,"documents_verified_hash":null}))
        .await;
    let other = json!([{"id":"abc","name":"Sertifikat QA","path":"storage/user_docs/other.jpg"}]).to_string();
    laravel::db::query!(
        "UPDATE user_rh SET file_ktp='storage/user_docs/test.jpg',dokumen_lainnya={other} WHERE id={target.id}"
    )
    .statement()
    .await?;
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"verify_documents"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":target.id,
        "documents_verified_hash":"f3cc7bf7fc05813d9daa38efd73f74dbe15c44ba73853fc1b82c4c0a60c135b0"}),
    )
    .await;
    laravel::db::query!("UPDATE user_rh SET file_ktp='storage/user_docs/changed.jpg' WHERE id={target.id}")
        .statement()
        .await?;
    app.get("/dashboard/user-management")
        .acting_as(&director)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn user_management_respects_division_and_director_permissions(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Management QA HR",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medical = create!(UserRh in "Human Resource" {
        full_name: "Management QA Medical",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={manager.id}")
        .statement()
        .await?;
    laravel::db::query!("UPDATE user_rh SET division='Medis' WHERE id={medical.id}")
        .statement()
        .await?;
    let form = json!({"full_name":"Management QA Created","position":"paramedic","role":"Staff",
        "division":"Medis","unit_code":"roxwood","new_pin":"8141"});
    app.get("/dashboard/user-management")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.post("/dashboard/user-management")
        .acting_as(&medical)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/user-management")
        .acting_as(&manager)
        .json(form.clone())
        .await
        .assert_redirect();
    let mut elevated = form.clone();
    elevated["role"] = json!("Director");
    app.post("/dashboard/user-management")
        .acting_as(&manager)
        .json(elevated)
        .await
        .assert_forbidden();
    let target = laravel::db::query!("SELECT id FROM user_rh WHERE full_name='Management QA Created'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = target.try_get("id")?;
    let path = format!(
        "managed-medical-documents/qa-user-management-{}.txt",
        std::process::id()
    );
    let file = std::path::Path::new("storage/app/private").join(&path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "QA document").unwrap();
    let other_docs = json!({"items":[{"name":"QA Sertifikat","path":path}]}).to_string();
    laravel::db::query!("UPDATE user_rh SET dokumen_lainnya={other_docs} WHERE id={id}")
        .statement()
        .await?;
    laravel::db::query!("UPDATE user_rh SET file_ktp={path},last_farmasi_web_login_at=CURRENT_TIMESTAMP WHERE id={id}")
        .statement()
        .await?;
    app.get("/dashboard/user-management")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UserManagement");
    app.get(format!("/dashboard/user-management/{id}/documents/pin"))
        .acting_as(&manager)
        .await
        .assert_not_found();
    app.get(format!("/dashboard/user-management/{id}/documents/file_ktp"))
        .acting_as(&manager)
        .await
        .assert_ok();
    app.get(format!("/dashboard/user-management/{id}/documents/other:0"))
        .acting_as(&manager)
        .await
        .assert_ok();
    app.get(format!("/dashboard/user-management/{id}/documents/other:99"))
        .acting_as(&manager)
        .await
        .assert_not_found();
    let staff = create!(UserRh {
        full_name: "Management QA Document Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get(format!("/dashboard/user-management/{id}/documents/file_ktp"))
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    std::fs::remove_file(file).unwrap();
    app.post(format!("/dashboard/user-management/{id}/delete"))
        .acting_as(&manager)
        .json(json!({"pin":"8141","reason":"QA test"}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn user_management_scopes_accounts_and_audits_changes(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Management QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Management QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Management QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    app.get("/dashboard/user-management").await.assert_redirect_to("/login");
    app.get("/dashboard/user-management")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/user-management/export")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/manage_users_export.php?view=all")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/manage_users_export.php?view=per_batch")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/manage_users_export.php?view=all")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/user-management/export")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/user-management/export?view=all&source=ems2")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/user-management/export?view=per_batch&source=ems2")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/user-management")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UserManagement");
    let payload = json!({
        "creator":{"name":"RH - QA Missing Identity","staff_id":"QA12345"},
        "dpjp":{"name":"Other Hospital","staff_id":"OTHER"},
        "medical_details":serde_json::to_string(&json!({"tim":{
            "asisten_1":{"user":{"full_name":"RH - ZZ Assistant","citizen_id":"QA67890"}},
            "asisten_2":"RH - ZZZ Inline (QA99999)"
        }})).unwrap()
    })
    .to_string();
    laravel::db::query!(
        r#"INSERT INTO medical_record_integrations
      (provider,hospital_code,remote_record_id,record_payload_json,payload_hash,last_pulled_at)
      VALUES ('medical_center','roxwood','qa-identity',{payload},repeat('0',64),CURRENT_TIMESTAMP)"#
    )
    .statement()
    .await?;
    app.get("/dashboard/user-management")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("identity_findings.0.remote_name", "QA Missing Identity")
        .equals("identity_findings.1.remote_name", "ZZ Assistant")
        .equals("identity_findings.2.remote_name", "ZZZ Inline")
        .equals("identity_findings.2.remote_citizen_id", "QA99999");
    let form = json!({"full_name":"New Management QA","position":"paramedic","role":"Staff",
        "division":"Medis","unit_code":"roxwood","batch":3,"new_pin":"8141","can_view_all_units":false});
    app.post("/dashboard/user-management")
        .acting_as(&director)
        .json(form.clone())
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"full_name":"New Management QA","batch":3}))
        .await;
    let row = laravel::db::query!("SELECT id FROM user_rh WHERE full_name='New Management QA'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let mut dated = form.clone();
    dated["update_dates"] = json!(true);
    dated["tanggal_naik_paramedic"] = json!("2026-12-01");
    app.post(format!("/dashboard/user-management/{id}/update"))
        .acting_as(&director)
        .json(dated)
        .await
        .assert_redirect();
    app.post(format!("/dashboard/user-management/{id}/update"))
        .acting_as(&director)
        .json(form.clone())
        .await
        .assert_redirect();
    let date = laravel::db::query!("SELECT tanggal_naik_paramedic::text AS date FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(date.try_get::<String>("date")?, "2026-12-01");
    let forbidden = format!("/dashboard/user-management/{}/update", other.id);
    app.post(&forbidden)
        .acting_as(&director)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/user-management/{}/update", director.id))
        .acting_as(&director)
        .json(form.clone())
        .await
        .assert_forbidden();
    let update = format!("/dashboard/user-management/{}/update", staff.id);
    app.post(&update)
        .acting_as(&director)
        .json(json!({"full_name":"Updated Management QA","position":"paramedic","role":"Staff","division":"Medis","unit_code":"roxwood","batch":3}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "account_update_logs",
        json!({"target_user_id":staff.id,"action_type":"edit"}),
    )
    .await;
    let lifecycle = format!("/dashboard/user-management/{}/lifecycle", staff.id);
    app.post(&lifecycle)
        .acting_as(&director)
        .json(json!({"action":"resign","reason":"QA"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":staff.id,"is_active":0,"resign_reason":"QA"}))
        .await;
    app.post(&lifecycle)
        .acting_as(&director)
        .json(json!({"action":"reactivate"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":staff.id,"is_active":1}))
        .await;
    Ok(())
}

#[laravel::test]
async fn account_deletion_requires_director_pin_and_preserves_history(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let director = create!(UserRh in "Human Resource" {
        full_name: "Deletion QA Director",
        password: "8141",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let target = create!(UserRh {
        full_name: "Deletion QA Target",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let url = format!("/dashboard/user-management/{}/delete", target.id);
    app.post(&url)
        .acting_as(&director)
        .json(json!({"pin":"1234","reason":"QA delete"}))
        .await
        .assert_status(422);
    let uid = target.id as i32;
    db::query!("INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start) VALUES ({uid},'Deletion QA Target',CURRENT_TIMESTAMP)")
        .statement()
        .await?;
    app.post(&url)
        .acting_as(&director)
        .json(json!({"pin":"8141","reason":"QA delete"}))
        .await
        .assert_status(422);
    db::query!("DELETE FROM user_farmasi_sessions WHERE user_id={uid}")
        .statement()
        .await?;
    let director_id = director.id as i32;
    db::query!("INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start) VALUES ({director_id},'Deletion QA Target',CURRENT_TIMESTAMP)")
        .statement().await?;
    app.post(&url)
        .acting_as(&director)
        .json(json!({"pin":"8141","reason":"QA delete"}))
        .await
        .assert_status(422);
    db::query!("DELETE FROM user_farmasi_sessions WHERE medic_name='Deletion QA Target'")
        .statement()
        .await?;
    app.post(&url)
        .acting_as(&director)
        .json(json!({"pin":"8141","reason":"QA delete"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "account_update_logs",
        json!({"target_user_id":target.id,"action_type":"delete"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn unavailable_user_documents_are_recovered_with_audit_and_reverification(
    app: Application,
) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Recovery Manager QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let target = create!(UserRh {
        full_name: "Recovery Target QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Recovery Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = target.id as i32;
    let other = outsider.id as i32;
    db::query!("UPDATE user_rh SET file_ktp='storage/user_docs/qa.png',documents_verified_hash='old' WHERE id={id} OR id={other}")
        .statement().await?;
    let endpoint = format!("/dashboard/user-management/{id}/documents/file_ktp/recover");
    app.post(&endpoint)
        .acting_as(&target)
        .attach("file", Attachment::fake_image("qa.png", 32, 32))
        .form([("reason", "Archive")])
        .await
        .assert_forbidden();
    app.post(&format!(
        "/dashboard/user-management/{other}/documents/file_ktp/recover"
    ))
    .acting_as(&manager)
    .attach("file", Attachment::fake_image("qa.png", 32, 32))
    .form([("reason", "Archive")])
    .await
    .assert_not_found();
    app.post(&endpoint)
        .acting_as(&manager)
        .attach("file", Attachment::fake_image("qa.png", 32, 32))
        .form([("reason", "Archive checked")])
        .await
        .assert_redirect_to("/dashboard/user-management");
    app.assert_database_has(
        "user_document_recoveries",
        json!({"user_id":id,"restored_by":manager.id,"reason":"Archive checked"}),
    )
    .await;
    app.assert_database_has("user_rh", json!({"id":id,"documents_verified_hash":null}))
        .await;
    app.get(&format!("/dashboard/user-management/{id}/documents/file_ktp"))
        .acting_as(&manager)
        .await
        .assert_ok();
    Ok(())
}
