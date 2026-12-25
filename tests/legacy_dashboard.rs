use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_dashboard_links_require_login_and_preserve_filters(app: Application) -> laravel::Result<()> {
    let path = "/dashboard/rekap_farmasi.php";
    app.get(path).await.assert_redirect_to("/login");
    let user = create!(UserRh in "Secretary" {
        full_name: "QA Legacy User",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/sertifikat_heli_pendaftaran.php?period=42")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/heli-certificate-registration?period=42");
    app.get("/dashboard/sertifikat_heli_pendaftaran.php?period=-1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/heli-certificate-registration");
    app.get("/dashboard/manage_users.php?view=all&check_identity_duty=1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/user-management?view=all&check_identity_duty=1#identity-audit");
    app.get("/dashboard/rekap_farmasi.php?range=today&unit=roxwood&next=https%3A%2F%2Fexample.com")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary?range=today&unit=roxwood");
    app.get("/dashboard/rekap_farmasi.php?show_all=1&range=today")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary?show_all=1&range=today");
    app.get("/dashboard/farmasi_billing_audit.php?range=custom&from=2026-01-01&to=2026-01-31&focus_date=2026-01-05&focus_medic=42")
        .acting_as(&user).await.assert_redirect_to("/dashboard/pharmacy-billing-audit?range=custom&from=2026-01-01&to=2026-01-31&focus_date=2026-01-05&focus_medic=42");
    app.get("/dashboard/specialist_medics.php?position=Co.%20Asst&unit=alta&view=source&search=QA&next=evil")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/specialist-medics?position=co_asst&unit=alta&view=source&search=QA");
    app.get("/dashboard/forensic_medics.php?position=Dokter%20Umum&unit=roxwood")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/forensic-medics?position=general_practitioner&unit=roxwood");
    app.get("/dashboard/forensic_medics.php?position=invalid&unit=invalid")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/forensic-medics");
    app.get("/dashboard/medical_roster.php")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-directory");
    app.get("/dashboard/input_dokumen_medis.php?medic_id=42")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-documents?medic_id=42");
    app.get("/dashboard/input_dokumen_medis.php?medic_id=-1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-documents");
    app.get("/dashboard/struktur_organisasi.php?view=pdf&orientation=L")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/organization-structure/pdf?orientation=landscape&preview=1");
    app.get("/dashboard/struktur_organisasi.php?view=pdf&orientation=P")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/organization-structure/pdf?orientation=portrait&preview=1");
    app.get("/dashboard/laporan_absensi.php")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/attendance-report");
    app.get("/dashboard/laporan_absensi.php?type=daily&start=2026-12-03&end=2026-12-08")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/attendance-report?range=daily&start=2026-12-03");
    app.get("/dashboard/laporan_absensi.php?type=custom&start=2026-12-03&end=2026-12-08")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/attendance-report?range=custom&start=2026-12-03&end=2026-12-08");
    app.get("/dashboard/laporan_absensi.php?type=weekly")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/attendance-report?range=weekly");
    app.get("/dashboard/training_group_generator.php?batch=23")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/training-groups?batch=23");
    app.get("/dashboard/training_group_generator.php?batch=23&export=text")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/training-groups/export?batch=23&format=text");
    app.get("/dashboard/training_group_generator.php?batch=23&export=excel&unit=alta")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/training-groups/export?batch=23&format=excel&unit=alta");
    app.get("/dashboard/training_group_generator.php?batch=99&export=text")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/training-groups");
    app.get("/dashboard/tracking_cuti_resign.php?status=on_cuti&batch=12")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/leave-monitoring?status=on_cuti&batch=12");
    app.get("/dashboard/tracking_cuti_resign.php?status=all&batch=all")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/leave-monitoring?status=all");
    app.get("/dashboard/pengajuan_cuti_resign.php?tab=resign")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/leave-requests?tab=resign");
    app.get("/dashboard/pengajuan_cuti_resign.php?tab=approval")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/leave-requests?tab=approval");
    let ga = create!(UserRh in "General Affair" {
        full_name: "Legacy GA QA", role: "Head Manager", unit_code: "roxwood",
        password: "qa-pin", is_active: 1, is_verified: 1
    })
    .await?;
    app.get(
        "/dashboard/general_affair_kerjasama_history.php?range=custom&from=2026-12-01&to=2026-12-31&institution_id=42",
    )
    .acting_as(&ga)
    .await
    .assert_redirect_to("/dashboard/cooperation-history?range=custom&from=2026-12-01&to=2026-12-31&institution_id=42");
    app.get("/dashboard/general_affair_kerjasama_input.php?range=week4&cooperation_id=42")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/cooperation-inputs?range=week4&cooperation_id=42");
    app.get("/dashboard/general_affair_kerjasama_input.php?cooperation_id=0")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/cooperation-inputs");
    app.get("/dashboard/rekam_medis_view.php?id=31&unit=roxwood")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-records/source/31?unit=roxwood");
    app.get("/dashboard/rekam_medis_view.php?id=-1")
        .acting_as(&user)
        .await
        .assert_status(404);
    app.get("/dashboard/rekam_medis.php")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-records/create");
    app.get("/dashboard/rekam_medis_edit.php?id=901")
        .await
        .assert_redirect_to("/login");
    let record = db::query!(
        "INSERT INTO medical_records (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id)
         VALUES ('MR-LEGACY-QA','Patient QA','CIDQA123','QA report','standard','minor',{user.id}) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
         VALUES ('roxwood',901,'MR-LEGACY-QA',CURRENT_TIMESTAMP,
         jsonb_build_object('cells',jsonb_build_array('date','MR-LEGACY-QA','Patient QA','Civilian','CIDQA123')))"
    )
    .statement()
    .await?;
    app.get("/dashboard/rekam_medis_view.php?id=901")
        .acting_as(&user)
        .await
        .assert_redirect_to(&format!("/dashboard/medical-records/{record}"));
    app.get("/dashboard/rekam_medis_edit.php?id=901")
        .acting_as(&user)
        .await
        .assert_redirect_to(&format!("/dashboard/medical-records/{record}/edit"));
    app.get("/dashboard/rekam_medis_edit.php?id=902&unit=roxwood")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-records/source/902?unit=roxwood");
    app.get("/dashboard/rekam_medis_edit.php?id=901&mode=forensic_private")
        .acting_as(&user)
        .await
        .assert_status(404);
    let private_record = db::query!(
        "INSERT INTO medical_records (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,created_by,operasi_type)
         VALUES ('MR-PRIVATE-LEGACY-QA','Private QA','CIDQA456','QA report','forensic_private',{user.id},'minor') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!("INSERT INTO ems2_private_record_links (source_id,local_record_id) VALUES (903,{private_record})")
        .statement()
        .await?;
    let medic = create!(UserRh in "Medis" {
        full_name: "QA Legacy Medical Staff", role: "Staff", unit_code: "roxwood",
        password: "qa-pin", is_active: 1, is_verified: 1
    })
    .await?;
    app.get("/dashboard/rekam_medis_edit.php?id=903&mode=forensic_private")
        .acting_as(&medic)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let director = create!(UserRh in "Executive" {
        full_name: "QA Legacy Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/rekam_medis_edit.php?id=903&mode=forensic_private")
        .acting_as(&director)
        .await
        .assert_redirect_to(&format!("/dashboard/forensic/medical-records/{private_record}/edit"));
    app.get("/dashboard/rekam_medis_view.php?id=903&mode=forensic_private")
        .acting_as(&director)
        .await
        .assert_redirect_to(&format!("/dashboard/forensic/medical/{private_record}"));
    app.get("/dashboard/forensic_medical_records_view.php?id=903&mode=standard")
        .acting_as(&director)
        .await
        .assert_redirect_to(&format!("/dashboard/forensic/medical/{private_record}"));
    app.get("/dashboard/rekam_medis_view.php?id=901&unit=alta")
        .acting_as(&user)
        .await
        .assert_redirect_to(&format!("/dashboard/medical-records/{record}"));
    let programmer = create!(UserRh in "Executive" {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    for (legacy, destination) in app::http::handlers::legacy_dashboard::PAGES {
        app.get(legacy)
            .acting_as(&programmer)
            .await
            .assert_redirect_to(destination);
    }
    Ok(())
}

#[laravel::test]
async fn legacy_promotion_review_preserves_filters_and_detail_access(app: Application) -> laravel::Result<()> {
    let reviewer = create!(UserRh in "Executive" {
        full_name: "QA Legacy Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Legacy Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/review_pengajuan_jabatan.php?status=APPROVED&position=paramedic&next=evil")
        .acting_as(&reviewer)
        .await
        .assert_redirect_to("/dashboard/promotion-reviews?status=approved&position=paramedic");
    app.get("/dashboard/review_pengajuan_jabatan.php?id=42")
        .acting_as(&reviewer)
        .await
        .assert_redirect_to("/dashboard/promotion-requests/42");
    app.get("/dashboard/review_pengajuan_jabatan.php?id=42")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/review_pengajuan_jabatan.php?status=invalid&position=invalid&id=-1")
        .acting_as(&reviewer)
        .await
        .assert_redirect_to("/dashboard/promotion-reviews");
    Ok(())
}

#[laravel::test]
async fn legacy_record_filters_preserve_dates_and_forensic_scope(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Legacy Filters",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/rekam_medis_list.php?search=QA&date_from=2025-01-01&date_to=2025-01-31")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-records?search=QA&from=2025-01-01&to=2025-01-31");
    app.get("/dashboard/rekam_medis_list.php?mode=forensic_private&search=QA&date_from=2025-01-01")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/forensic/medical?search=QA&from=2025-01-01");
    app.get("/dashboard/forensic_medical_records_list.php?date_to=2025-01-31")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/forensic/medical?to=2025-01-31");
    app.get("/dashboard/ranking.php?range=custom&start=2025-01-01&end=2025-01-31")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard/medical-ranking?range=custom&start=2025-01-01&end=2025-01-31");
    app.get("/dashboard/forensic/medical?search=QA")
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn legacy_roxy_links_explain_disabled_settings_and_restricted_access(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Legacy Roxy Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    for path in [
        "/dashboard/ai_settings_personal.php",
        "/dashboard/ai_assistant_knowledge.php",
        "/dashboard/ai_assistant_monitoring.php",
    ] {
        app.get(path)
            .acting_as(&staff)
            .await
            .assert_redirect_to("/dashboard/roxy-chat");
    }
    app.get("/dashboard/ai_settings_personal.php")
        .acting_as(&staff)
        .follow_redirects()
        .await
        .assert_ok()
        .assert_see("Pengaturan provider AI pribadi dinonaktifkan");
    app.get("/dashboard/roxy-knowledge")
        .header("Accept", "application/json")
        .acting_as(&staff)
        .await
        .assert_status(403);
    Ok(())
}
