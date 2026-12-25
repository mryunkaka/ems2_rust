use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn forensic_medics_show_document_requirements_and_promotion_dates(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "QA Forensic Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "QA Forensic Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='co_asst',tanggal_masuk='2020-01-01',tanggal_naik_paramedic='2022-02-02',tanggal_naik_co_asst='2024-03-03',file_ktp='qa',file_kta='qa',file_skb='qa',sertifikat_class_paramedic='qa',sertifikat_class_co_asst='qa' WHERE id={medic.id}")
        .statement().await?;
    app.get("/dashboard/forensic-medics")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.name", "QA Forensic Medic")
        .equals("medics.0.promotion", "2024-03-03")
        .equals("medics.0.class", "Completed")
        .equals("medics.0.certificates", "Lengkap")
        .equals("medics.0.certificate_detail", "5 syarat terpenuhi")
        .equals("medics.0.minor", false);
    let source = json!({"tanggal_naik_co_asst":"2023-02-01","sertifikat_operasi_kecil":true}).to_string();
    let baseline = json!({"tanggal_naik_co_asst":"2024-03-03","sertifikat_operasi_kecil":false}).to_string();
    db::query!("INSERT INTO ems2_forensic_medics_snapshots(source_id,local_id,source_fields,local_fields) VALUES ({medic.id},{medic.id},{source}::jsonb,{baseline}::jsonb)")
        .statement().await?;
    app.get("/dashboard/forensic-medics")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.promotion", "2023-02-01")
        .equals("medics.0.minor", true);
    db::query!("UPDATE user_rh SET tanggal_naik_co_asst='2025-01-01' WHERE id={medic.id}")
        .statement()
        .await?;
    app.get("/dashboard/forensic-medics")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.promotion", "2025-01-01");
    db::query!("UPDATE user_rh SET position='specialist',sertifikat_operasi_kecil='qa',file_visum='storage/user_docs/qa-visum.pdf' WHERE id={medic.id}")
        .statement().await?;
    app.get("/dashboard/forensic-medics")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.minor", true)
        .equals("medics.0.visum", true)
        .equals("medics.0.certificates", "Belum Lengkap")
        .equals("medics.0.certificate_detail", "Kurang: Operasi Besar, Operasi Plastik");
    let unauthorized = create!(UserRh {
        full_name: "QA Forensic Unauthorized",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get(&format!("/dashboard/forensic-medics/{}/visum", medic.id))
        .acting_as(&unauthorized)
        .await
        .assert_forbidden();
    app.get(&format!("/dashboard/forensic-medics/{}/visum", medic.id))
        .acting_as(&director)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn forensic_lists_search_before_pagination_and_respect_ownership(app: Application) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Forensic Pagination Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Forensic Pagination Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO forensic_private_access_grants (medic_user_id,patients_view_own) VALUES ({owner.id},1)")
        .statement()
        .await?;
    db::query!("INSERT INTO forensic_private_patients (case_code,patient_name,case_type,incident_date,incident_location,created_by) SELECT 'QA-PAGE-'||n,'QA Patient '||n,'QA','2026-01-01'::date+n,'QA',{owner.id} FROM generate_series(1,30) n")
        .statement().await?;
    db::query!("INSERT INTO forensic_private_patients (case_code,patient_name,case_type,incident_date,incident_location,created_by) VALUES ('QA-HIDDEN','Hidden patient','QA',CURRENT_DATE,'QA',{other.id})")
        .statement().await?;
    app.get("/dashboard/forensic/patients")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 30)
        .has_count("items", 25);
    app.get("/dashboard/forensic/patients?page=2")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("page", 2)
        .has_count("items", 5);
    app.get("/dashboard/forensic/patients?search=QA-PAGE-1")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 11);
    app.get("/dashboard/forensic/patients?search=QA-HIDDEN")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 0)
        .has_count("items", 0);
    Ok(())
}

#[laravel::test]
async fn forensic_export_supports_legacy_position_filter_and_permissions(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "QA Export Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Export Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='specialist',specialist_degrees='Sp. B',tanggal_masuk='2020-01-01',tanggal_naik_dokter_spesialis='2025-04-03',file_ktp='qa',file_kta='qa',file_skb='qa' WHERE id={staff.id}")
        .statement().await?;
    app.get("/dashboard/forensic_medics_export.php?position=specialist")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.get("/dashboard/forensic_medics_export.php?position=specialist")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "forensic_medis_specialist_");
    app.get("/dashboard/forensic-medics?position=paramedic")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("position", "paramedic");
    app.get("/dashboard/forensic-medics/export?position=paramedic")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "forensic_medis_paramedic_");
    Ok(())
}

#[laravel::test]
async fn forensic_records_require_explicit_permissions_and_preserve_links(app: Application) -> laravel::Result<()> {
    let admin = create!(UserRh {
        full_name: "Forensic Records QA Admin",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Forensic Records QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive',position='general_practitioner' WHERE id={admin.id}")
        .statement()
        .await?;
    app.get("/dashboard/forensic/patients")
        .acting_as(&admin)
        .await
        .assert_ok();
    app.get("/dashboard/forensic/patients")
        .acting_as(&medic)
        .await
        .assert_forbidden();
    app.get("/dashboard/forensic-medics/export")
        .acting_as(&medic)
        .await
        .assert_forbidden();
    app.get("/dashboard/forensic-medics/export")
        .acting_as(&admin)
        .await
        .assert_ok();
    let permissions = json!({"can_view_forensic_medics":true,"can_view_all":true,"can_view_private_patients":true,"patients_view_all":true,
        "patients_create":true,"patients_edit":true,"patients_delete":true,"can_view_visum_results":true,
        "visum_view_all":true,"visum_create":true,"visum_edit":true,"visum_delete":true,
        "can_view_archive":true,"archive_view_all":true,"archive_create":true,"archive_edit":true,"archive_delete":true});
    app.post("/dashboard/forensic-access")
        .acting_as(&admin)
        .json(json!({"user_id":medic.id,"permissions":permissions}))
        .await
        .assert_redirect();
    app.get("/dashboard/forensic-medics/export")
        .acting_as(&medic)
        .await
        .assert_ok();
    let record=db::query!("INSERT INTO medical_records (record_code,remote_record_number,patient_name,patient_gender,medical_result_html,operasi_type,visibility_scope,created_by) VALUES ('QA-RECORD-CODE','QA-REMOTE-NUMBER','QA Private','Perempuan','QA','minor','forensic_private',{medic.id}) RETURNING id").select_one().await?.unwrap();
    let record: i32 = record.try_get("id")?;
    app.get("/dashboard/forensic/medical")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ForensicRecords");
    app.post("/dashboard/forensic/patients").acting_as(&medic).json(json!({"title":"QA","linked":record,"detail":"QA case","date":"2026-12-17","extra":"QA location","level":"confidential","status":"draft"})).await.assert_redirect();
    let row = db::query!("SELECT id FROM forensic_private_patients WHERE medical_record_id={record}")
        .select_one()
        .await?
        .unwrap();
    let patient: i64 = row.try_get("id")?;
    app.assert_database_has(
        "forensic_private_patients",
        json!({"id":patient,"medical_record_no":"QA-RECORD-CODE","patient_name":"QA Private","gender":"female"}),
    )
    .await;
    app.post(&format!("/dashboard/forensic/patients/{patient}/status"))
        .acting_as(&medic)
        .json(json!({"status":"active"}))
        .await
        .assert_redirect();
    app.assert_database_has("forensic_private_patients", json!({"id":patient,"status":"active"}))
        .await;
    app.assert_database_has(
        "forensic_private_record_logs",
        json!({
            "medical_record_id":patient,"resource_type":"private_patients","action":"edited",
            "notes":"Status diubah menjadi active."
        }),
    )
    .await;
    app.post(&format!("/dashboard/forensic/patients/{patient}/status"))
        .acting_as(&medic)
        .json(json!({"status":"invalid"}))
        .await
        .assert_status(422);
    app.get("/dashboard/forensic/patients")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("history_visible", true)
        .satisfies("items.0.history", |logs: Vec<serde_json::Value>| logs.len() >= 2);
    app.get("/dashboard/forensic/patients")
        .acting_as(&medic)
        .await
        .assert_inertia()
        .equals("history_visible", false)
        .has_count("items.0.history", 0);
    app.post("/dashboard/forensic/visum").acting_as(&medic).json(json!({"title":"Visum","linked":patient,"person":admin.id,"date":"2026-12-17","detail":"QA requester","notes":"QA finding","status":"draft"})).await.assert_redirect();
    let visum_row = db::query!("SELECT id,visum_code FROM forensic_visum_results WHERE private_patient_id={patient}")
        .select_one()
        .await?
        .unwrap();
    let visum: i64 = visum_row.try_get("id")?;
    let visum_code: String = visum_row.try_get("visum_code")?;
    assert!(visum_code.starts_with("FVR-"));
    app.post("/dashboard/forensic/archive")
        .acting_as(&medic)
        .json(json!({"title":"QA archive","detail":"Visum","status":"stored"}))
        .await
        .assert_status(422);
    assert!(
        db::query!("SELECT id FROM forensic_archives WHERE archive_title='QA archive'")
            .select_one()
            .await?
            .is_none()
    );
    app.post("/dashboard/forensic/archive")
        .acting_as(&medic)
        .json(json!({"title":"QA archive","detail":"Visum","person":visum,"status":"stored"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "forensic_archives",
        json!({"visum_result_id":visum,"archive_title":"QA archive"}),
    )
    .await;
    app.post(&format!("/dashboard/forensic/patients/{patient}/delete"))
        .acting_as(&medic)
        .await
        .assert_redirect();
    app.assert_database_has("forensic_private_patients", json!({"id":patient}))
        .await;
    app.get("/dashboard/forensic/visum").acting_as(&medic).await.assert_ok();
    app.get("/dashboard/forensic/archive")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.assert_database_has(
        "forensic_resource_audits",
        json!({"resource_type":"visum","action":"create"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn private_medical_creation_is_separate_from_standard_records(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let admin = create!(UserRh {
        full_name: "Private QA Admin",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Private QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive',position='general_practitioner' WHERE id={admin.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    app.post("/dashboard/forensic-access")
        .acting_as(&admin)
        .json(json!({"user_id":medic.id,"permissions":{"can_view_all":true,"can_create":true,"can_edit":true,"can_delete":true}}))
        .await
        .assert_redirect();
    app.get("/dashboard/forensic/medical-create")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecordCreate");
    let doctor = admin.id.to_string();
    let assistant = medic.id.to_string();
    let fields = [
        ("patient_name", "QA Private Patient"),
        ("patient_citizen_id", "QA123456"),
        ("patient_occupation", "Civilian"),
        ("patient_dob", "2000-01-01"),
        ("patient_gender", "Laki-laki"),
        ("medical_result_html", "<p>QA</p>"),
        ("doctor_id", doctor.as_str()),
        ("assistant_ids[0]", assistant.as_str()),
        ("operasi_type", "minor"),
    ];
    app.post("/dashboard/forensic/medical-create")
        .acting_as(&medic)
        .attach(
            "ktp_file",
            laravel::http::client::Attachment::fake_image("ktp.png", 32, 32),
        )
        .form(fields)
        .await
        .assert_redirect();
    app.post("/dashboard/forensic/medical-create")
        .acting_as(&medic)
        .attach(
            "ktp_file",
            laravel::http::client::Attachment::fake_image("ktp.png", 32, 32),
        )
        .attach(
            "supporting_image_files[0]",
            laravel::http::client::Attachment::fake_image("support.png", 32, 32),
        )
        .attach(
            "visum_letter_file",
            laravel::http::client::Attachment::fake_image("letter.png", 32, 32),
        )
        .form(fields)
        .await
        .assert_redirect_to("/dashboard/forensic/medical");
    app.assert_database_has(
        "medical_records",
        json!({"patient_name":"QA Private Patient","visibility_scope":"forensic_private"}),
    )
    .await;
    let id = db::query!("SELECT id FROM medical_records WHERE patient_name='QA Private Patient'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    db::query!(
        "INSERT INTO ems2_private_record_links(source_id,local_record_id,conflict_fields)
        VALUES (987,{id},ARRAY['_team'])"
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/forensic/medical/{id}"))
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecord")
        .equals("can_modify", true)
        .equals("record.documents.0.available", true)
        .satisfies("private_conflicts", |fields: Vec<String>| fields == ["_team"]);
    assert!(db::query!("SELECT id FROM forensic_private_record_logs WHERE medical_record_id={id} AND resource_type='rekam_medis_private' AND action='viewed'")
        .select_one().await?.is_some());
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&medic)
        .await
        .assert_status(404);
    app.get(&format!("/dashboard/forensic/medical/{id}/documents/visum/0"))
        .acting_as(&medic)
        .await
        .assert_ok();
    db::query!("UPDATE medical_records SET visum_letter_file_path='storage/missing-qa.png' WHERE id={id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/forensic/medical/{id}"))
        .acting_as(&medic)
        .await
        .assert_inertia()
        .satisfies("record.documents", |docs: Vec<serde_json::Value>| {
            docs.iter()
                .any(|doc| doc["kind"] == "visum" && doc["available"] == false)
        });
    app.get(&format!("/dashboard/forensic/medical-records/{id}/edit"))
        .acting_as(&medic)
        .await
        .assert_ok();
    app.post(&format!("/dashboard/forensic/medical-records/{id}/update"))
        .acting_as(&medic)
        .form(fields)
        .await
        .assert_redirect_to(&format!("/dashboard/forensic/medical/{id}"));
    app.post(&format!("/dashboard/forensic/medical-records/{id}/delete"))
        .acting_as(&medic)
        .await
        .assert_redirect();
    assert!(db::query!("SELECT id FROM forensic_private_record_logs WHERE medical_record_id={id} AND resource_type='rekam_medis_private' AND action='deleted'")
        .select_one().await?.is_some());
    Ok(())
}

#[laravel::test]
async fn private_medical_search_checks_creation_and_ownership(app: Application) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Private Search Owner",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Private Search Other",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO forensic_private_access_grants (medic_user_id,can_create) VALUES ({owner.id},1)")
        .statement()
        .await?;
    let private = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,created_by) VALUES ('Search Private QA','QA','forensic_private','minor',{owner.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,created_by) VALUES ('Search Private Other','QA','forensic_private','minor',{other.id}),('Search Private Standard','QA','standard','minor',{owner.id})").statement().await?;
    app.get("/ajax/search_private_medical_records.php?q=Search%20Private")
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.get("/ajax/search_private_medical_records.php?q=S")
        .acting_as(&owner)
        .await
        .assert_json(json!([]));
    app.get("/ajax/search_private_medical_records.php?q=Search%20Private")
        .acting_as(&owner)
        .await
        .assert_json_path("0.id", private);
    Ok(())
}

#[laravel::test]
async fn legacy_forensic_actions_preserve_permissions_links_and_audits(app: Application) -> laravel::Result<()> {
    let admin = create!(UserRh {
        full_name: "Forensic Legacy Admin QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Forensic Legacy Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive',position='general_practitioner' WHERE id={admin.id}")
        .statement()
        .await?;
    let record = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,operasi_type,visibility_scope,created_by) VALUES ('QA Forensic','QA','minor','forensic_private',{admin.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let path = "/dashboard/forensic_action.php";
    let patient_form = json!({"action":"save_private_patient","medical_record_id":record,"case_type":"QA case",
        "incident_date":"2026-12-19","incident_location":"QA location","status":"draft"});
    app.post(path)
        .acting_as(&outsider)
        .json(patient_form.clone())
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&admin)
        .json(patient_form)
        .await
        .assert_redirect();
    let patient = db::query!("SELECT id FROM forensic_private_patients WHERE medical_record_id={record}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&admin)
        .json(json!({"action":"update_case_status","case_id":patient,"status":"active"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&admin)
        .json(
            json!({"action":"save_visum","private_patient_id":patient,"doctor_user_id":admin.id,
        "examination_date":"2026-12-19","requesting_party":"QA requester","finding_summary":"QA findings"}),
        )
        .await
        .assert_redirect();
    let visum = db::query!("SELECT id FROM forensic_visum_results WHERE private_patient_id={patient}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&admin)
        .json(json!({"action":"update_visum_status","visum_id":visum,"status":"issued"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&admin)
        .json(
            json!({"action":"save_archive","private_patient_id":patient,"visum_result_id":visum,
        "archive_title":"QA archive","document_type":"QA document"}),
        )
        .await
        .assert_redirect();
    let archive = db::query!("SELECT id FROM forensic_archives WHERE visum_result_id={visum}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&admin)
        .json(json!({"action":"update_archive_status","archive_id":archive,"status":"sealed"}))
        .await
        .assert_redirect();
    app.assert_database_has("forensic_archives", json!({"id":archive,"status":"sealed"}))
        .await;
    app.post(path)
        .acting_as(&outsider)
        .json(json!({"action":"delete_archive","archive_id":archive}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&admin)
        .json(json!({"action":"delete_archive","archive_id":archive}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&admin)
        .json(json!({"action":"delete_visum","visum_id":visum}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&admin)
        .json(json!({"action":"delete_private_patient","case_id":patient}))
        .await
        .assert_redirect();
    assert!(
        db::query!("SELECT id FROM forensic_private_patients WHERE id={patient}")
            .select_one()
            .await?
            .is_none()
    );
    app.assert_database_has(
        "forensic_resource_audits",
        json!({"resource_type":"archive","resource_id":archive,"action":"delete"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn forensic_medics_unit_selection_requires_account_permission(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Forensic Unit QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/forensic-medics?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false);
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard/forensic-medics?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true);
    app.get("/dashboard/forensic-medics/export?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn private_medical_filters_apply_before_listing_and_preserve_permissions(
    app: Application,
) -> laravel::Result<()> {
    let admin = create!(UserRh {
        full_name: "QA Private Filter Admin",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO medical_records (patient_name,patient_citizen_id,medical_result_html,operasi_type,visibility_scope,created_by,created_at) VALUES
        ('Historical Private QA','QA-CITIZEN','QA','minor','forensic_private',{admin.id},'2025-01-15 12:00:00'),
        ('Other Private QA','OTHER','QA','minor','forensic_private',{admin.id},'2025-02-15 12:00:00'),
        ('Standard Private QA','QA-CITIZEN','QA','minor','standard',{admin.id},'2025-01-15 12:00:00')")
        .statement().await?;
    app.get("/dashboard/forensic/medical?search=QA-CITIZEN&from=2025-01-01&to=2025-01-31")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("default_period", false)
        .equals("items.0.title", "Historical Private QA")
        .has_count("items", 1);
    app.get("/dashboard/forensic/medical?from=2025-02-01&to=2025-02-28")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("items.0.title", "Other Private QA")
        .has_count("items", 1);
    app.get("/dashboard/forensic/medical")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("default_period", true)
        .has_count("items", 0);
    Ok(())
}

#[laravel::test]
async fn private_dump_history_requires_forensic_access_and_history_permission(app: Application) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Private Archive Owner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let reviewer = create!(UserRh {
        full_name: "Private Archive Reviewer QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let denied = create!(UserRh {
        full_name: "Private Archive Denied QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO forensic_private_access_grants (medic_user_id,can_view_own) VALUES ({owner.id},1)")
        .statement()
        .await?;
    db::query!("INSERT INTO forensic_private_access_grants (medic_user_id,can_view_all) VALUES ({reviewer.id},1)")
        .statement()
        .await?;
    let id: i32 = db::query!(r#"INSERT INTO medical_records
        (record_code,patient_name,medical_result_html,operasi_type,visibility_scope,created_by)
        VALUES ('QA-PRIVATE-ARCHIVE','Private Archive Patient','QA','minor','forensic_private',{owner.id}) RETURNING id"#)
        .select_one().await?.unwrap().try_get("id")?;
    db::query!(
        r#"INSERT INTO ems2_dump_assistant_archive
        (source_link_id,source_record_id,source_user_id,medical_record_id,full_name,sort_order,record_identity_hash,record_scope)
        SELECT 987653,987653,987653,id,'Private Historical Assistant',1,
          encode(sha256(convert_to(jsonb_build_array(record_code,patient_name,patient_citizen_id)::text,'UTF8')),'hex'),'forensic_private'
        FROM medical_records WHERE id={id}"#
    )
    .statement()
    .await?;
    let path = format!("/dashboard/forensic/medical/{id}");
    app.get(&path).acting_as(&denied).await.assert_forbidden();
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.dump_assistant_history", json!([]));
    app.get(&path)
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.dump_assistant_history.0", "Private Historical Assistant");
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&reviewer)
        .await
        .assert_not_found();
    Ok(())
}
