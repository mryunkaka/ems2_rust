use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn creating_standard_record_immediately_queues_validation_for_medical_affair(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let queue = laravel::queue::fake();
    let doctor = create!(UserRh {
        full_name: "Medical Affair QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Queue Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner',division='Medical Affair' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!("DELETE FROM system_ai_settings").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key,ai_max_queue_size,daily_request_limit) VALUES ('gemini',1,'qa-key',50,100)")
        .statement().await?;
    let d = doctor.id.to_string();
    let a = assistant.id.to_string();
    app.post("/dashboard/medical-records")
        .acting_as(&doctor)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .form([
            ("patient_name", "QA Patient"),
            ("patient_citizen_id", "QA123456"),
            ("patient_occupation", "Civilian"),
            ("patient_dob", "1990-01-01"),
            ("patient_gender", "Laki-laki"),
            ("medical_result_html", "<p>QA</p>"),
            ("doctor_id", d.as_str()),
            ("assistant_ids[]", a.as_str()),
            ("operasi_type", "minor"),
            ("jenis_operasi", "QA procedure"),
        ])
        .await
        .assert_redirect();
    let record: i32 = db::query!("SELECT id FROM medical_records WHERE patient_citizen_id='QA123456'")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    let row = db::query!("SELECT id FROM system_ai_request_queue WHERE job_type='medical_record_validation' AND requester_id={doctor.id} AND references_json::jsonb->>'record_id'={record}::text")
        .select_one().await?;
    assert!(row.is_some());
    queue.assert_pushed_times::<app::jobs::medical_record_validation::ValidateMedicalRecord>(1);
    Ok(())
}

#[laravel::test]
async fn medical_records_submit_point_reductions_for_active_cases_once(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let doctor = create!(UserRh {
        full_name: "Reduction QA Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Reduction QA Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor_id = doctor.id as i32;
    let assistant_id = assistant.id as i32;
    db::query!("UPDATE user_rh SET position = 'general_practitioner' WHERE id = {doctor_id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position = 'paramedic' WHERE id = {assistant_id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by)
        VALUES ('QA-DR',{doctor_id},'QA',CURRENT_DATE,40,{doctor_id}),
               ('QA-AS',{assistant_id},'QA',CURRENT_DATE,40,{doctor_id})"#
    )
    .statement()
    .await?;
    let d = doctor_id.to_string();
    let a = assistant_id.to_string();
    app.post("/dashboard/medical-records")
        .acting_as(&doctor)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .form([
            ("patient_name", "QA Patient"),
            ("patient_citizen_id", "QA123456"),
            ("patient_occupation", "Civilian"),
            ("patient_dob", "1990-01-01"),
            ("patient_gender", "Laki-laki"),
            ("medical_result_html", "<p>QA</p>"),
            ("doctor_id", d.as_str()),
            ("assistant_ids[]", a.as_str()),
            ("operasi_type", "minor"),
            ("jenis_operasi", "QA procedure"),
        ])
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM medical_records WHERE patient_citizen_id = 'QA123456'")
        .select_one()
        .await?
        .unwrap();
    let record: i32 = row.try_get("id")?;
    for recipient in [doctor_id, assistant_id] {
        app.assert_database_has(
            "user_inbox",
            json!({"user_id":recipient,"type":"medical_record","title":"Kontak Masuk Rekam Medis"}),
        )
        .await;
    }
    app.assert_database_has("disciplinary_point_reduction_requests",
        json!({ "medical_record_id": record, "subject_user_id": doctor_id, "reduction_type": "dpjp_minor", "reduction_points": 6,
            "submitted_by": doctor_id, "notes": format!("Otomatis dari rekam medis {} | Pasien: QA Patient | Peran: DPJP",
                db::query!("SELECT record_code FROM medical_records WHERE id={record}").select_one().await?.unwrap().try_get::<String>("record_code")?) })).await;
    app.assert_database_has("disciplinary_point_reduction_requests",
        json!({ "medical_record_id": record, "subject_user_id": assistant_id, "reduction_type": "assistant_minor", "reduction_points": 2 })).await;
    app.post(&format!("/dashboard/medical-records/{record}/update"))
        .acting_as(&doctor)
        .json(
            json!({ "patient_name": "QA Patient", "patient_citizen_id": "QA123456", "patient_occupation": "Civilian",
            "patient_dob": "1990-01-01", "patient_gender": "Laki-laki", "medical_result_html": "<p>Updated</p>",
            "doctor_id": doctor_id, "assistant_ids": [assistant_id], "operasi_type": "minor", "jenis_operasi": "QA" }),
        )
        .await
        .assert_redirect();
    let row = db::query!(
        "SELECT COUNT(*) AS count FROM disciplinary_point_reduction_requests WHERE medical_record_id = {record}"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<i64>("count")?, 2);
    app.post(&format!("/dashboard/medical-records/{record}/delete"))
        .acting_as(&doctor)
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_point_reduction_requests",
        json!({ "subject_user_id": doctor_id, "status": "rejected" }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn new_disciplinary_case_backfills_standard_medical_records(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Backfill Manager QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Backfill Medic QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let subject = medic.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={subject}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO medical_records (record_code,patient_name,medical_result_html,assistant_id,operasi_type,visibility_scope,created_at)
        VALUES ('QA-OLD','QA Patient','QA',{subject},'major','standard','2025-04-28 10:00:00'),
               ('QA-PRIVATE','QA Private','QA',{subject},'major','forensic_private','2025-04-28 10:00:00')"#)
        .statement().await?;
    let indication = db::query!("INSERT INTO disciplinary_indications (code,name,default_points,tolerance_type) VALUES ('qa-backfill','QA',20,'tolerable') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    app.post("/dashboard/disciplinary-cases")
        .acting_as(&manager)
        .json(json!({"subject_id":subject,"name":"QA case","date":"2026-12-20","indications":[indication]}))
        .await
        .assert_redirect();
    let row = db::query!("SELECT r.id FROM disciplinary_point_reduction_requests r JOIN medical_records m ON m.id=r.medical_record_id WHERE m.record_code='QA-OLD' AND r.subject_user_id={subject} AND r.reduction_type='assistant_major' AND r.activity_date='2025-04-28' AND r.submitted_by={subject} AND r.notes='Otomatis dari rekam medis QA-OLD | Pasien: QA Patient | Peran: Asisten'")
        .select_one().await?;
    assert!(row.is_some());
    let private = db::query!("SELECT r.id FROM disciplinary_point_reduction_requests r JOIN medical_records m ON m.id=r.medical_record_id WHERE m.record_code='QA-PRIVATE'")
        .select_one().await?;
    assert!(private.is_none());
    Ok(())
}
