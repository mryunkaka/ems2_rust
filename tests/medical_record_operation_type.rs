use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn medical_record_creation_and_update_validate_and_roll_back(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let doctor = create!(UserRh {
        full_name: "Operation Type QA Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Operation Type QA Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    let d = doctor.id.to_string();
    let a = assistant.id.to_string();
    app.post("/dashboard/medical-records")
        .acting_as(&doctor)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .attach(
            "supporting_image_files[]",
            Attachment::fake_image("original.png", 32, 32),
        )
        .form([
            ("patient_name", "Operation QA"),
            ("patient_citizen_id", "QAORIF01"),
            ("patient_occupation", "Civilian"),
            ("patient_dob", "1990-01-01"),
            ("patient_gender", "Laki-laki"),
            ("medical_result_html", "<p>QA</p>"),
            ("doctor_id", d.as_str()),
            ("assistant_ids[]", a.as_str()),
            ("operasi_type", "minor"),
            ("jenis_operasi", "ORIF Radius"),
        ])
        .await
        .assert_redirect();
    let row = db::query!("SELECT id,operasi_type FROM medical_records WHERE patient_citizen_id='QAORIF01'")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<String>("operasi_type")?, "major");
    let id: i32 = row.try_get("id")?;
    let timestamps = db::query!("SELECT created_at BETWEEN (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 minute' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 minute' AS local_time, length(record_code)=23 AND record_code ~ '^MR-[0-9]+-[0-9]+-[0-9A-F]+$' AS code_format, left(record_code,11) = 'MR-' || to_char(created_at,'YYYYMMDD') AS code_date FROM medical_records WHERE id={id}")
        .select_one()
        .await?
        .unwrap();
    assert!(timestamps.try_get::<bool>("local_time")?);
    assert!(timestamps.try_get::<bool>("code_format")?);
    assert!(timestamps.try_get::<bool>("code_date")?);
    let original = db::query!("SELECT mri_file_path FROM medical_records WHERE id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<Option<String>>("mri_file_path")?;
    assert!(original.is_some());
    app.post(&format!("/dashboard/medical-records/{id}/update"))
        .acting_as(&doctor)
        .json(json!({
            "patient_name":"Operation QA", "patient_citizen_id":"QAORIF01",
            "patient_occupation":"Civilian", "patient_dob":"1990-01-01",
            "patient_gender":"Laki-laki", "medical_result_html":"<p>QA</p>",
            "doctor_id":doctor.id, "assistant_ids":[assistant.id],
            "operasi_type":"minor", "jenis_operasi":"open reduction internal fixation"
        }))
        .await
        .assert_redirect();
    app.assert_database_has("medical_records", json!({"id":id,"operasi_type":"major"}))
        .await;
    let updated_local: bool = db::query!("SELECT updated_at BETWEEN (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 minute' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 minute' AS local_time FROM medical_records WHERE id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("local_time")?;
    assert!(updated_local);
    for _ in 0..2 {
        app.post(&format!("/dashboard/medical-records/{id}/update"))
            .acting_as(&doctor)
            .attach("supporting_image_files[]", Attachment::fake_image("new.png", 32, 32))
            .form([
                ("patient_name", "Operation QA"),
                ("patient_citizen_id", "QAORIF01"),
                ("patient_occupation", "Civilian"),
                ("patient_dob", "1990-01-01"),
                ("patient_gender", "Laki-laki"),
                ("medical_result_html", "<p>QA</p>"),
                ("doctor_id", d.as_str()),
                ("assistant_ids[]", a.as_str()),
                ("operasi_type", "major"),
                ("jenis_operasi", "ORIF Radius"),
            ])
            .await
            .assert_redirect();
    }
    let images = db::query!("SELECT mri_file_path, (SELECT count(*) FROM medical_record_supporting_images WHERE medical_record_id={id}) AS extra FROM medical_records WHERE id={id}")
        .select_one().await?.unwrap();
    assert_eq!(images.try_get::<Option<String>>("mri_file_path")?, original);
    assert_eq!(images.try_get::<i64>("extra")?, 2);
    for dob in ["1899-12-31", "2999-01-01", "2001-02-29"] {
        app.post(&format!("/dashboard/medical-records/{id}/update"))
            .acting_as(&doctor)
            .json(json!({
                "patient_name":"Operation QA", "patient_citizen_id":"QAORIF01",
                "patient_occupation":"Civilian", "patient_dob":dob,
                "patient_gender":"Laki-laki", "medical_result_html":"<p>QA</p>",
                "doctor_id":doctor.id, "assistant_ids":[assistant.id],
                "operasi_type":"major", "jenis_operasi":"ORIF Radius"
            }))
            .await
            .assert_status(422);
    }
    app.assert_database_has("medical_records", json!({"id":id,"patient_dob":"1990-01-01"}))
        .await;
    for result in ["<p><br></p>", "<div>&nbsp;</div>", "<script>alert(1)</script>"] {
        app.post(&format!("/dashboard/medical-records/{id}/update"))
            .acting_as(&doctor)
            .json(json!({
                "patient_name":"Operation QA", "patient_citizen_id":"QAORIF01",
                "patient_occupation":"Civilian", "patient_dob":"1990-01-01",
                "patient_gender":"Laki-laki", "medical_result_html":result,
                "doctor_id":doctor.id, "assistant_ids":[assistant.id],
                "operasi_type":"major", "jenis_operasi":"ORIF Radius"
            }))
            .await
            .assert_status(422);
    }
    db::query!(
        "ALTER TABLE medical_record_assistants ADD CONSTRAINT qa_reject_assistant CHECK (sort_order < 0) NOT VALID"
    )
    .statement()
    .await?;
    app.post("/dashboard/medical-records")
        .acting_as(&doctor)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .form([
            ("patient_name", "Rollback QA"),
            ("patient_citizen_id", "QAROLLBACK"),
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
        .assert_status(500);
    let count = db::query!("SELECT count(*) AS count FROM medical_records WHERE patient_citizen_id='QAROLLBACK'")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(count.try_get::<i64>("count")?, 0);
    Ok(())
}
