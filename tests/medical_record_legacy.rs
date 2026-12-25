use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_medical_record_forms_preserve_scope_and_files(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let doctor = create!(UserRh {
        full_name: "Legacy QA Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Legacy QA Assistant",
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
    app.post("/dashboard/rekam_medis_action.php")
        .acting_as(&doctor)
        .attach("ktp_file", Attachment::fake_image("ktp.png", 32, 32))
        .attach("mri_file", Attachment::fake_image("mri.png", 32, 32))
        .form([
            ("patient_name", "Legacy QA Patient"),
            ("patient_citizen_id", "QALEGACY01"),
            ("patient_occupation", "Civilian"),
            ("patient_dob", "1990-01-01"),
            ("patient_gender", "Laki-laki"),
            ("medical_result_html", "<p>QA report</p>"),
            ("doctor_id", d.as_str()),
            ("assistant_ids[]", a.as_str()),
            ("operasi_type", "minor"),
            ("jenis_operasi", "ORIF Radius"),
            ("visibility_scope", "standard"),
            ("redirect_to", "rekam_medis.php"),
        ])
        .await
        .assert_redirect_to("/dashboard/medical-records/create");
    let row =
        db::query!("SELECT id, mri_file_path, operasi_type FROM medical_records WHERE patient_citizen_id='QALEGACY01'")
            .select_one()
            .await?
            .unwrap();
    let id: i32 = row.try_get("id")?;
    assert!(row.try_get::<Option<String>>("mri_file_path")?.is_some());
    assert_eq!(row.try_get::<String>("operasi_type")?, "major");
    app.post("/dashboard/rekam_medis_edit_action.php")
        .acting_as(&doctor)
        .json(json!({"id":id,"visibility_scope":"forensic_private",
            "patient_name":"Legacy QA Patient","patient_citizen_id":"QALEGACY01",
            "patient_occupation":"Civilian","patient_dob":"1990-01-01","patient_gender":"Laki-laki",
            "medical_result_html":"<p>QA update</p>","doctor_id":doctor.id,
            "assistant_ids":[assistant.id],"operasi_type":"minor"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/rekam_medis_edit_action.php")
        .acting_as(&doctor)
        .json(
            json!({"id":id,"visibility_scope":"standard","redirect_to":"https://example.org/",
            "patient_name":"Legacy QA Updated","patient_citizen_id":"QALEGACY01",
            "patient_occupation":"Civilian","patient_dob":"1990-01-01","patient_gender":"Laki-laki",
            "medical_result_html":"<p>QA update</p>","doctor_id":doctor.id,
            "assistant_ids":[assistant.id],"operasi_type":"minor"}),
        )
        .await
        .assert_redirect_to("/dashboard/medical-records");
    app.assert_database_has(
        "medical_records",
        json!({"id":id,"patient_name":"Legacy QA Updated","visibility_scope":"standard"}),
    )
    .await;
    app.post("/dashboard/rekam_medis_edit_action.php")
        .acting_as(&doctor)
        .json(json!({"id":id,"visibility_scope":"standard",
            "patient_name":"Legacy QA Updated","patient_citizen_id":"QALEGACY01",
            "patient_occupation":"Civilian","patient_dob":"1990-01-01","patient_gender":"Laki-laki",
            "medical_result_html":r##"<p align="center" onclick="alert(1)"><font color="#ff0000">Merah</font> <a href="https://example.org/report?a=1&amp;b=2" onclick="alert(1)">Referensi</a> <a href="javascript:alert(1)">Buruk</a></p>"##,
            "doctor_id":doctor.id,"assistant_ids":[assistant.id],"operasi_type":"minor"}))
        .await.assert_redirect();
    let html: String = db::query!("SELECT medical_result_html FROM medical_records WHERE id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("medical_result_html")?;
    assert!(html.contains("text-align: center"));
    assert!(html.contains("color: #ff0000"));
    assert!(html.contains("https://example.org/report?a=1&amp;b=2"));
    assert!(!html.contains("javascript:"));
    assert!(!html.contains("onclick"));
    Ok(())
}
