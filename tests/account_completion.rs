use app::models::UserRh;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn leave_restrictions_apply_to_legacy_and_current_record_pages(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Leave Route QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET position='general_practitioner',tanggal_lahir_ic='1998-04-28',
         file_kontrak_kerja='qa/contract.png',cuti_status='active',
         cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,
         cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date WHERE id={user.id}"
    )
    .statement()
    .await?;
    let user = UserRh::find_or_fail(user.id).await?;
    for path in [
        "/dashboard/medical-records",
        "/dashboard/rekam_medis_list.php",
        "/dashboard/rekam_medis_view.php?id=1",
        "/dashboard/medical-center-records",
        "/dashboard/pharmacy-summary",
        "/dashboard/rekap_farmasi.php",
    ] {
        app.get(path)
            .acting_as(&user)
            .await
            .assert_redirect_to("/dashboard/leave-requests");
        app.get(path)
            .acting_as(&user)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
    }
    app.get("/dashboard/medical-records/create")
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/dashboard/rekam_medis.php")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-records/create");
    let doctor = user.id.to_string();
    let assistant = create!(UserRh {
        full_name: "Leave Route Assistant QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    let assistant = assistant.id.to_string();
    app.post("/dashboard/medical-records")
        .acting_as(&user)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .form([
            ("patient_name", "Leave Route Patient QA"),
            ("patient_citizen_id", "QALEAVEROUTE"),
            ("patient_occupation", "Civilian"),
            ("patient_dob", "1990-01-01"),
            ("patient_gender", "Laki-laki"),
            ("medical_result_html", "<p>QA</p>"),
            ("doctor_id", doctor.as_str()),
            ("assistant_ids[]", assistant.as_str()),
            ("operasi_type", "minor"),
            ("jenis_operasi", "Pemeriksaan"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has("medical_records", json!({"patient_citizen_id":"QALEAVEROUTE"}))
        .await;
    laravel::db::query!("UPDATE user_rh SET cuti_status='inactive' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-records").acting_as(&user).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn login_lands_on_the_source_page_for_each_account_state(app: Application) -> laravel::Result<()> {
    for (name, position, complete, destination) in [
        (
            "Incomplete Login QA",
            "general_practitioner",
            false,
            "/dashboard/account-settings",
        ),
        ("Trainee Login QA", "trainee", true, "/dashboard"),
        (
            "Medical Login QA",
            "general_practitioner",
            true,
            "/dashboard/pharmacy-summary",
        ),
    ] {
        let user = create!(UserRh {
            full_name: name,
            password: "1234",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "roxwood"
        })
        .await?;
        laravel::db::query!("UPDATE user_rh SET position={position} WHERE id={user.id}")
            .statement()
            .await?;
        if complete {
            laravel::db::query!("UPDATE user_rh SET tanggal_lahir_ic='1998-04-28',file_kontrak_kerja='qa/contract.png' WHERE id={user.id}")
                .statement().await?;
        }
        app.post("/login")
            .json(json!({"full_name":name,"pin":"1234"}))
            .await
            .assert_redirect_to(destination);
    }
    Ok(())
}

#[laravel::test]
async fn incomplete_accounts_can_update_settings_before_using_dashboard(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Completion QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='specialist' WHERE id={user.id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Completion QA","pin":"1234"}))
        .await;
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/account-settings");
    app.get("/dashboard/account-settings")
        .with_cookies_from(&login)
        .await
        .assert_ok();
    app.get("/dashboard/setting_akun.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect();
    laravel::db::query!("UPDATE user_rh SET tanggal_lahir_ic='1998-04-28' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/account-settings");
    app.get("/dashboard/data")
        .with_cookies_from(&login)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    laravel::db::query!("UPDATE user_rh SET file_kontrak_kerja='qa/contract.png' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/account-settings");
    laravel::db::query!("UPDATE user_rh SET specialist_degrees='Sp. B' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard").with_cookies_from(&login).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn trainee_needs_birth_date_but_can_access_without_contract(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Trainee Completion QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='trainee' WHERE id={user.id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Trainee Completion QA","pin":"1234"}))
        .await;
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/account-settings");
    laravel::db::query!("UPDATE user_rh SET tanggal_lahir_ic='1998-04-28' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard").with_cookies_from(&login).await.assert_ok();
    Ok(())
}
