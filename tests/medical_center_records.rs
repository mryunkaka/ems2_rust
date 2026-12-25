use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;

#[laravel::test]
async fn medical_center_list_includes_live_records_and_prefers_newer_local_mirrors(
    app: Application,
) -> laravel::Result<()> {
    use app::http::handlers::medical_center_monitor::{CachedRecord, import_cached_records};
    use laravel::db;
    use serde_json::json;

    let user = create!(UserRh {
        full_name: "Center Freshness QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let cached: Vec<CachedRecord> = serde_json::from_value(json!([{
        "payload":{"id":"fresh-qa","hospital":"roxwood","nama_pasien":"Cached QA"},
        "record_code":"QA-CACHE","patient_name":"Cached QA","event":"2026-12-17 10:00:00",
        "updated":"2026-12-17 10:00:00"
    }]))
    .unwrap();
    import_cached_records(cached, true, true).await?;
    db::query!("INSERT INTO medical_records (source_provider,source_hospital,remote_record_id,patient_name,remote_event_at,remote_updated_at,visibility_scope,medical_result_html,operasi_type) VALUES ('medical_center','roxwood','fresh-qa','Updated QA','2026-12-18 10:00:00','2026-12-18 10:00:00','standard','QA','minor'),('medical_center','roxwood','extra-qa','Extra QA','2026-12-16 10:00:00','2026-12-16 10:00:00','standard','QA','minor')")
        .statement().await?;
    app.get("/dashboard/medical-center-records")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("count", 2)
        .equals("rows.0.patient", "Updated QA")
        .equals("rows.0.snapshot", false);
    app.get("/dashboard/medical-center-records?include_api=false")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("count", 1)
        .equals("rows.0.patient", "Cached QA")
        .equals("rows.0.snapshot", true);
    Ok(())
}
use support::create;

#[laravel::test]
async fn medical_center_list_exposes_review_status_without_an_error_message(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Center Review QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("INSERT INTO medical_record_api_sync_runs (provider,hospital_code,status,pages_fetched,started_at,finished_at) VALUES ('medical_center','roxwood','needs_review',3,'2026-12-01','2026-12-01')")
        .statement()
        .await?;
    app.get("/dashboard/medical-center-records")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("latest.0", "needs_review")
        .equals("latest.1", false)
        .equals("latest.2", 3);
    Ok(())
}

#[laravel::test]
async fn medical_center_snapshot_displays_structured_clinical_fields(app: Application) -> laravel::Result<()> {
    use app::http::handlers::medical_center_monitor::{CachedRecord, import_cached_records};
    let user = create!(UserRh {
        full_name: "Clinical Snapshot QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let records: Vec<CachedRecord> = serde_json::from_value(json!([{
        "payload":{"id":"clinical-qa","hospital":"roxwood","nama_pasien":"QA Patient"},
        "record_code":"QA-CLINICAL","patient_name":"QA Patient","event":"2026-12-17 10:00:00",
        "remote_anamnesis":"Keluhan QA","remote_blood_pressure":"120/80","medications":"Obat QA",
        "patient_phone":"123456"
    }]))
    .unwrap();
    import_cached_records(records, true, true).await?;
    app.get("/dashboard/medical-center-records/source/clinical-qa")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterSource")
        .equals("sections.0.fields.0.1", "Keluhan QA")
        .equals("sections.1.fields.2.1", "120/80")
        .equals("sections.4.fields.3.1", "Obat QA")
        .equals("patient_fields.0.1", "123456");
    Ok(())
}

#[laravel::test]
async fn medical_center_records_are_read_only_and_exclude_private_data(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Center QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Center Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let actor = user.id as i32;
    db::query!(
        r#"INSERT INTO medical_records (source_provider,source_hospital,patient_name,created_by,visibility_scope,medical_result_html,operasi_type)
      VALUES ('medical_center','roxwood','QA Public',{actor},'standard','QA','minor'),
      ('medical_center','roxwood','QA Private',{actor},'forensic_private','QA','minor')"#
    )
    .statement()
    .await?;
    let path = "/dashboard/medical-center-records";
    app.get(path).await.assert_redirect_to("/login");
    app.get(path).acting_as(&other).await.assert_forbidden();
    app.get(&format!("{path}?search=QA"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterRecords")
        .equals("count", 1);
    Ok(())
}
