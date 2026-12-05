use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn private_search_test_app() -> Application {
    let database_url = std::env::var("EMS2_PRIVATE_SEARCH_TEST_DATABASE_URL")
        .expect("EMS2_PRIVATE_SEARCH_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_private_search_test"),
        "private-medical-search tests may only use loopback ems2_private_search_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user(id: i64, name: &str, role: &str, division: Option<&str>) -> User {
    User {
        id,
        full_name: name.to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: role.to_owned(),
        division: division.map(str::to_owned),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!(
        "DROP TABLE IF EXISTS forensic_private_record_logs, medical_record_supporting_images, medical_record_assistants, medical_records, forensic_private_access_grants, user_rh"
    )
    .update()
    .await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL UNIQUE, can_view_all TINYINT(1) NOT NULL DEFAULT 0, can_view_own TINYINT(1) NOT NULL DEFAULT 0, can_create TINYINT(1) NOT NULL DEFAULT 0, can_edit TINYINT(1) NOT NULL DEFAULT 0, can_delete TINYINT(1) NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id BIGINT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NOT NULL, position VARCHAR(80) NULL, is_active TINYINT(1) NOT NULL DEFAULT 1, cuti_status VARCHAR(20) NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE medical_record_assistants (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id BIGINT NOT NULL, assistant_user_id BIGINT NOT NULL, sort_order INT NOT NULL DEFAULT 1)")
        .update().await?;
    laravel::db::query!("CREATE TABLE medical_records (id BIGINT NOT NULL PRIMARY KEY, record_code VARCHAR(80) NULL, patient_name VARCHAR(150) NULL, patient_citizen_id VARCHAR(80) NULL, patient_dob DATE NULL, patient_gender VARCHAR(40) NULL, patient_blood_type VARCHAR(20) NULL, patient_phone VARCHAR(20) NULL, patient_address VARCHAR(255) NULL, patient_status VARCHAR(50) NULL, patient_occupation VARCHAR(80) NULL, jenis_operasi VARCHAR(120) NULL, operasi_type VARCHAR(30) NULL, medical_result_html TEXT NULL, ktp_file_path VARCHAR(255) NULL, mri_file_path VARCHAR(255) NULL, visum_letter_file_path VARCHAR(255) NULL, doctor_id BIGINT NULL, assistant_id BIGINT NULL, source_provider VARCHAR(50) NULL, visibility_scope VARCHAR(40) NOT NULL DEFAULT 'standard', created_by BIGINT NULL, created_at DATETIME NOT NULL, updated_at DATETIME NULL, remote_record_number VARCHAR(100) NULL, remote_location VARCHAR(255) NULL, remote_anamnesis LONGTEXT NULL, remote_diagnosis TEXT NULL, remote_past_medical_history TEXT NULL, remote_family_history TEXT NULL, remote_allergy_history TEXT NULL, remote_medication_history TEXT NULL, remote_general_condition VARCHAR(255) NULL, remote_gcs VARCHAR(100) NULL, remote_blood_pressure VARCHAR(100) NULL, remote_pulse VARCHAR(100) NULL, remote_respiratory_rate VARCHAR(100) NULL, remote_temperature VARCHAR(100) NULL, remote_oxygen_saturation VARCHAR(100) NULL, remote_operation_name VARCHAR(500) NULL, remote_operation_start_at VARCHAR(100) NULL, remote_operation_end_at VARCHAR(100) NULL, remote_operation_steps LONGTEXT NULL, remote_operation_result LONGTEXT NULL, remote_anesthesia_type VARCHAR(255) NULL, remote_anesthesia_officer VARCHAR(255) NULL, remote_preop_medications LONGTEXT NULL, remote_postop_medications LONGTEXT NULL, remote_aldrete LONGTEXT NULL, remote_laboratory_result LONGTEXT NULL, remote_radiology_result LONGTEXT NULL, remote_postop_advice LONGTEXT NULL, remote_photos_json LONGTEXT NULL, remote_dpjp_json LONGTEXT NULL, remote_assistants_json LONGTEXT NULL, remote_payload_json LONGTEXT NULL, remote_medical_details_json LONGTEXT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE medical_record_supporting_images (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id BIGINT NOT NULL, file_path VARCHAR(255) NOT NULL, sort_order INT NOT NULL DEFAULT 1)")
        .update().await?;
    laravel::db::query!("CREATE TABLE forensic_private_record_logs (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id BIGINT NOT NULL, resource_type VARCHAR(30) NOT NULL DEFAULT 'rekam_medis_private', action ENUM('created','viewed','edited','deleted') NOT NULL, actor_user_id BIGINT NULL, actor_name_snapshot VARCHAR(150) NULL, notes VARCHAR(255) NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update().await?;
    laravel::db::query!("INSERT INTO medical_records (id, record_code, patient_name, patient_citizen_id, patient_dob, visibility_scope, created_by, created_at) VALUES (1, 'SYN-PRIVATE-001', 'Synthetic Private Alpha', 'SYN-CITIZEN-001', '2000-01-02', 'forensic_private', 42, '2026-12-05 10:00:00'), (2, 'SYN-PRIVATE-002', 'Synthetic Private Beta', 'SYN-CITIZEN-002', '2001-02-03', 'forensic_private', 43, '2026-12-05 11:00:00'), (3, 'SYN-STANDARD-003', 'Synthetic Standard Gamma', 'SYN-CITIZEN-003', '2002-03-04', 'standard', 42, '2026-12-05 12:00:00'), (4, 'SYN-PRIVATE-004', 'Synthetic Private Delta', 'SYN-CITIZEN-004', '2003-04-05', 'forensic_private', 44, '2026-12-05 13:00:00')")
        .insert().await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, can_view_all, can_view_own, can_create, can_edit, can_delete) VALUES (44, 0, 1, 0, 1, 0), (45, 1, 0, 0, 0, 0), (46, 1, 0, 1, 0, 0)")
        .insert().await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, position) VALUES (1, 'Synthetic Doctor', 'Medic'), (2, 'Synthetic Assistant', 'Medic'), (3, 'Synthetic Assistant Two', 'Medic'), (42, 'Synthetic Forensic Medic', 'Medic'), (43, 'Synthetic Standard Medic', 'Medic'), (44, 'Synthetic Granted Medic', 'Medic'), (45, 'Synthetic Read Only', 'Medic'), (46, 'Synthetic Granted Viewer', 'Medic'), (47, 'Synthetic Unassigned', 'Medic'), (48, 'Programmer Roxwood', 'Programmer'), (50, 'Synthetic Medic on Leave', 'Medic')")
        .insert().await?;
    laravel::db::query!("UPDATE user_rh SET cuti_status = 'active', cuti_start_date = CURRENT_DATE(), cuti_end_date = CURRENT_DATE() WHERE id = 50")
        .update().await?;
    laravel::db::query!("UPDATE medical_records SET patient_occupation = 'Civilian', patient_gender = 'Perempuan', jenis_operasi = 'ORIF', operasi_type = 'major', doctor_id = 1, assistant_id = 2 WHERE id = 1")
        .update().await?;
    laravel::db::query!("UPDATE medical_records SET doctor_id = 1, assistant_id = 2 WHERE id = 4")
        .update()
        .await?;
    laravel::db::query!("UPDATE medical_records SET medical_result_html = '<p>Hasil sintetis</p><script>alert(1)</script>', ktp_file_path = 'storage/medical_records/ktp/synthetic-ktp.jpg', mri_file_path = 'storage/medical_records/mri/synthetic-mri.jpg' WHERE id = 1")
        .update().await?;
    let remote_dpjp_json = r#"{"local_name":"Synthetic Remote Doctor","local_citizen_id":"SYN-STAFF-5"}"#;
    let remote_assistants_json = r#"[{"local_name":"Synthetic Assistant","local_citizen_id":"SYN-STAFF-6"}]"#;
    let remote_photos_json =
        r#"["https://medicalcenterime.my.id/photos/synthetic.jpg","https://evil.example/phish.jpg"]"#;
    let remote_medical_details_json = r#"{"obat_obatan":["Synthetic medicine","Synthetic medicine"]}"#;
    laravel::db::query!("INSERT INTO medical_records (id, record_code, patient_name, patient_citizen_id, patient_dob, source_provider, visibility_scope, created_by, created_at, updated_at, remote_record_number, remote_location, remote_anamnesis, remote_diagnosis, remote_dpjp_json, remote_assistants_json, remote_photos_json, remote_medical_details_json) VALUES (5, 'SYN-MC-005', 'Synthetic Medical Center Epsilon', 'SYN-CITIZEN-005', '2004-05-06', 'medical_center', 'standard', 42, '2026-12-05 14:00:00', '2026-12-05 14:30:00', 'MC-SYN-005', 'Synthetic Unit', 'Synthetic complaint', 'Synthetic diagnosis', {remote_dpjp_json}, {remote_assistants_json}, {remote_photos_json}, {remote_medical_details_json})")
        .insert().await?;
    laravel::db::query!(
        "INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id, sort_order) VALUES (1, 2, 1), (4, 2, 1)"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO medical_record_supporting_images (medical_record_id, file_path, sort_order) VALUES (1, 'storage/medical_records/mri/synthetic-mri.jpg', 1), (1, 'storage/medical_records/mri/synthetic-extra.jpg', 2)")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = private_search_test_app)]
async fn medical_record_list_scopes_modes_grants_search_and_actions(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let private_own = app
        .get("/api/ui/medical-records?mode=forensic_private")
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .await;
    private_own.assert_ok();
    assert_eq!(
        private_own.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert_eq!(private_own.json()["total"], 1);
    assert_eq!(private_own.json()["items"][0]["id"], 4);
    assert_eq!(private_own.json()["items"][0]["canEdit"], true);

    let own_detail = app
        .get("/api/ui/medical-records/4?mode=forensic_private")
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .await;
    own_detail.assert_ok();
    assert_eq!(
        own_detail.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert_eq!(own_detail.json()["record"]["id"], 4);
    assert_eq!(own_detail.json()["record"]["doctorId"], 1);
    assert_eq!(own_detail.json()["record"]["assistantMembers"][0]["id"], 2);
    assert_eq!(
        own_detail.json()["record"]["assistantMembers"][0]["fullName"],
        "Synthetic Assistant"
    );
    assert_eq!(own_detail.json()["record"]["history"].as_array().unwrap().len(), 0);
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) AS total FROM forensic_private_record_logs WHERE medical_record_id = 4 AND action = 'viewed'")
            .scalar::<i64>().await?.unwrap_or_default(),
        1
    );

    let all_detail = app
        .get("/api/ui/medical-records/1?mode=forensic_private")
        .acting_as(&user(45, "Synthetic Read Only", "Staff", Some("Medis")))
        .await;
    all_detail.assert_ok();
    let all_detail_body = all_detail.json();
    let clinical_text = all_detail_body["record"]["medicalResultText"].as_str().unwrap();
    assert!(clinical_text.contains("Hasil sintetis"));
    assert!(!clinical_text.contains('<'));
    assert_eq!(all_detail.json()["record"]["attachments"].as_array().unwrap().len(), 3);

    let native_detail = app
        .get("/api/ui/medical-records/1?mode=forensic_private")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    native_detail.assert_ok();
    assert_eq!(native_detail.json()["record"]["history"].as_array().unwrap().len(), 2);
    app.get("/api/ui/medical-records/3?mode=forensic_private")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await
        .assert_status(404);
    app.get("/api/ui/medical-records/1?mode=forensic_private")
        .acting_as(&user(47, "Synthetic Unassigned", "Staff", Some("Medis")))
        .await
        .assert_status(403);

    let remote_detail = app
        .get("/api/ui/medical-records/5")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    remote_detail.assert_ok();
    let remote_body = remote_detail.json();
    let remote = &remote_body["record"]["remote"];
    assert_eq!(remote["recordNumber"], "MC-SYN-005");
    assert_eq!(remote["dpjp"]["name"], "Synthetic Remote Doctor");
    assert_eq!(remote["dpjp"]["identifier"], "SYN-STAFF-5");
    assert_eq!(remote["assistants"][0]["identifier"], "SYN-STAFF-6");
    assert_eq!(remote["sections"][0]["fields"][0]["value"], "Synthetic complaint");
    assert_eq!(remote["sections"][4]["fields"][3]["value"], "Synthetic medicine");
    assert_eq!(remote["photos"].as_array().unwrap().len(), 1);
    assert_eq!(
        remote["photos"][0],
        "https://medicalcenterime.my.id/photos/synthetic.jpg"
    );

    let private_all = app
        .get("/api/ui/medical-records?mode=forensic_private&search=Alpha")
        .acting_as(&user(46, "Synthetic Granted Viewer", "Staff", Some("Medis")))
        .await;
    private_all.assert_ok();
    assert_eq!(private_all.json()["total"], 1);
    assert_eq!(private_all.json()["items"][0]["id"], 1);
    assert_eq!(private_all.json()["items"][0]["canEdit"], false);

    let view_all_without_create = app
        .get("/api/ui/medical-records?mode=forensic_private")
        .acting_as(&user(45, "Synthetic Read Only", "Staff", Some("Medis")))
        .await;
    view_all_without_create.assert_ok();
    assert_eq!(view_all_without_create.json()["total"], 3);
    app.get("/api/ui/medical-records?mode=forensic_private")
        .acting_as(&user(47, "Synthetic Unassigned", "Staff", Some("Medis")))
        .await
        .assert_status(403);

    let standard = app
        .get("/api/ui/medical-records?mode=standard&search=SYN-STANDARD-003")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    standard.assert_ok();
    assert_eq!(standard.json()["total"], 1);
    assert_eq!(standard.json()["items"][0]["id"], 3);
    assert_eq!(standard.json()["items"][0]["canEdit"], true);
    app.get("/medical-records/edit?id=3&mode=standard")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await
        .assert_ok();
    app.get("/dashboard/rekam_medis_edit.php?id=3&mode=standard")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await
        .assert_ok();

    let standard_other = app
        .get("/api/ui/medical-records?mode=standard")
        .acting_as(&user(43, "Synthetic Standard Medic", "Staff", Some("Medis")))
        .await;
    standard_other.assert_ok();
    assert_eq!(standard_other.json()["total"], 2);
    assert_eq!(standard_other.json()["items"][0]["canEdit"], false);

    let standard_programmer = app
        .get("/api/ui/medical-records?mode=standard")
        .acting_as(&user(48, "Programmer Roxwood", "Staff", None))
        .await;
    standard_programmer.assert_ok();
    assert!(
        standard_programmer.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == 3 && item["canEdit"].as_bool() == Some(true))
    );

    let custom_range = app
        .get("/api/ui/medical-records?mode=standard&date_from=2026-12-05&date_to=2026-12-05")
        .acting_as(&user(43, "Synthetic Standard Medic", "Staff", Some("Medis")))
        .await;
    custom_range.assert_ok();
    assert_eq!(custom_range.json()["total"], 2);

    let rejected_other_owner = app
        .post("/api/ui/medical-records/3/edit")
        .acting_as(&user(43, "Synthetic Standard Medic", "Staff", Some("Medis")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"patientName":"Rejected synthetic update","patientCitizenId":"SYN-CITIZEN-003","patientDob":"2002-03-04","patientGender":"Laki-laki","medicalResult":"No","doctorId":1,"assistantIds":[2],"operationType":"minor","mode":"standard"}))
        .await;
    rejected_other_owner.assert_status(403);

    let saved_standard = app
        .post("/api/ui/medical-records/3/edit")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"patientName":"Synthetic Updated Patient","patientCitizenId":"SYN-CITIZEN-003","patientOccupation":"Synthetic work","patientDob":"2002-03-04","patientPhone":"","patientGender":"Laki-laki","patientAddress":"Synthetic address","patientStatus":"Stable","medicalResult":"<img src=x onerror=alert(1)> Clinical result","doctorId":1,"assistantIds":[2,3,2],"operationType":"minor","jenisOperasi":"Synthetic procedure","mode":"standard"}))
        .await;
    saved_standard.assert_ok();
    assert_eq!(saved_standard.json()["success"], true);
    let stored_result: Option<String> =
        laravel::db::query!("SELECT medical_result_html FROM medical_records WHERE id = 3")
            .scalar()
            .await?;
    assert_eq!(
        stored_result.as_deref(),
        Some("&lt;img src=x onerror=alert(1)&gt; Clinical result")
    );
    let saved_assistants: Option<String> = laravel::db::query!("SELECT GROUP_CONCAT(CONCAT(assistant_user_id, ':', sort_order) ORDER BY sort_order SEPARATOR ',') AS team FROM medical_record_assistants WHERE medical_record_id = 3")
        .scalar().await?;
    assert_eq!(saved_assistants.as_deref(), Some("2:1,3:2"));

    let old_ktp = "storage/medical_records/ktp/synthetic-replaced-ktp.png";
    std::fs::create_dir_all("storage/medical_records/ktp")?;
    std::fs::write(old_ktp, b"synthetic old image")?;
    laravel::db::query!("UPDATE medical_records SET ktp_file_path = {old_ktp} WHERE id = 3")
        .update()
        .await?;

    // The first image is already stored when the malformed second image is rejected.
    // Verify validation cleanup removes the staged file and preserves the old KTP.
    let ktp_directory = std::path::Path::new("storage/medical_records/ktp");
    let files_before = std::fs::read_dir(ktp_directory)?.count();
    let rejected_upload = app
        .post("/api/ui/medical-records/3/edit")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("patientName", "Synthetic Updated Patient"),
            ("patientCitizenId", "SYN-CITIZEN-003"),
            ("patientDob", "2002-03-04"),
            ("patientGender", "Laki-laki"),
            ("medicalResult", "Synthetic validation test"),
            ("doctorId", "1"),
            ("assistantIds[]", "2"),
            ("operationType", "minor"),
            ("mode", "standard"),
        ])
        .attach(
            "ktpFile",
            laravel::http::client::Attachment::fake_image("staged.png", 8, 8),
        )
        .attach(
            "supportingImageFiles[]",
            laravel::http::client::Attachment::from_data(
                b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec(),
                "invalid.png",
            ),
        )
        .await;
    rejected_upload.assert_status(422);
    assert_eq!(
        std::fs::read_dir(ktp_directory)?.count(),
        files_before,
        "rejected batch leaves no staged KTP image"
    );

    let uploaded = app
        .post("/api/ui/medical-records/3/edit")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("patientName", "Synthetic Updated Patient"),
            ("patientCitizenId", "SYN-CITIZEN-003"),
            ("patientDob", "2002-03-04"),
            ("patientGender", "Laki-laki"),
            ("medicalResult", "Synthetic upload test"),
            ("doctorId", "1"),
            ("assistantIds[]", "2"),
            ("operationType", "minor"),
            ("mode", "standard"),
        ])
        .attach(
            "ktpFile",
            laravel::http::client::Attachment::fake_image("replacement.png", 8, 8),
        )
        .attach(
            "supportingImageFiles[]",
            laravel::http::client::Attachment::fake_image("support-one.png", 8, 8),
        )
        .attach(
            "supportingImageFiles[]",
            laravel::http::client::Attachment::fake_image("support-two.png", 8, 8),
        )
        .await;
    uploaded.assert_ok();
    let uploaded_ktp: Option<String> = laravel::db::query!("SELECT ktp_file_path FROM medical_records WHERE id = 3")
        .scalar()
        .await?;
    let uploaded_mri: Option<String> = laravel::db::query!("SELECT mri_file_path FROM medical_records WHERE id = 3")
        .scalar()
        .await?;
    assert!(
        uploaded_ktp
            .as_deref()
            .unwrap_or_default()
            .starts_with("storage/medical_records/ktp/")
    );
    assert!(
        uploaded_mri
            .as_deref()
            .unwrap_or_default()
            .starts_with("storage/medical_records/mri/")
    );
    assert!(
        !std::path::Path::new(old_ktp).exists(),
        "replaced KTP is removed after commit"
    );
    let remaining_support: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM medical_record_supporting_images WHERE medical_record_id = 3"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(
        remaining_support, 1,
        "first uploaded image becomes the MRI image; second remains supporting"
    );
    let uploaded_support: Option<String> = laravel::db::query!("SELECT file_path FROM medical_record_supporting_images WHERE medical_record_id = 3 ORDER BY sort_order DESC LIMIT 1")
        .scalar().await?;
    app.get(format!(
        "/ajax/secure_file.php?path={}",
        uploaded_ktp.as_deref().unwrap_or_default()
    ))
    .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
    .await
    .assert_ok();
    app.get(format!(
        "/ajax/secure_file.php?path={}",
        uploaded_mri.as_deref().unwrap_or_default()
    ))
    .acting_as(&user(43, "Synthetic Standard Medic", "Staff", Some("Medis")))
    .await
    .assert_ok();
    for relative in [
        uploaded_ktp.as_deref(),
        uploaded_mri.as_deref(),
        uploaded_support.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        assert!(std::path::Path::new(relative).is_file());
        std::fs::remove_file(relative)?;
    }

    let legacy_edit = app
        .post("/dashboard/rekam_medis_edit_action.php")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("id", "3"),
            ("patient_name", "Synthetic Legacy Edit"),
            ("patient_citizen_id", "SYN-CITIZEN-003"),
            ("patient_dob", "2002-03-04"),
            ("patient_gender", "Laki-laki"),
            ("medical_result_html", "Synthetic legacy action"),
            ("doctor_id", "1"),
            ("assistant_ids[]", "2"),
            ("operasi_type", "minor"),
            ("mode", "standard"),
        ])
        .await;
    legacy_edit.assert_ok();

    let old_visum = "storage/medical_records/visum_letter/synthetic-old-visum.png";
    std::fs::create_dir_all("storage/medical_records/visum_letter")?;
    std::fs::write(old_visum, b"synthetic old visum")?;
    laravel::db::query!("UPDATE medical_records SET visum_letter_file_path = {old_visum} WHERE id = 4")
        .update()
        .await?;
    let visum_upload = app
        .post("/api/ui/medical-records/4/edit")
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .form([
            ("patientName", "Synthetic Private Delta"),
            ("patientCitizenId", "SYN-CITIZEN-004"),
            ("patientDob", "2003-04-05"),
            ("patientGender", "Perempuan"),
            ("medicalResult", "Private synthetic note"),
            ("doctorId", "1"),
            ("assistantIds[]", "2"),
            ("operationType", "minor"),
            ("mode", "forensic_private"),
        ])
        .attach(
            "visumLetterFile",
            laravel::http::client::Attachment::fake_image("replacement-visum.png", 8, 8),
        )
        .await;
    visum_upload.assert_ok();
    assert!(
        !std::path::Path::new(old_visum).exists(),
        "replaced visum is removed after commit"
    );
    let new_visum: Option<String> =
        laravel::db::query!("SELECT visum_letter_file_path FROM medical_records WHERE id = 4")
            .scalar()
            .await?;
    let new_visum = new_visum.expect("new private visum path is stored");
    assert!(std::path::Path::new(&new_visum).is_file());
    app.get(format!("/ajax/secure_file.php?path={new_visum}"))
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .await
        .assert_ok();
    app.get(format!("/ajax/secure_file.php?path={new_visum}"))
        .acting_as(&user(47, "Synthetic Unassigned", "Staff", Some("Medis")))
        .await
        .assert_status(403);
    std::fs::remove_file(&new_visum)?;

    app.post("/api/ui/medical-records/5/edit")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"patientName":"No","patientCitizenId":"SYN-CITIZEN-005","patientDob":"2004-05-06","patientGender":"Laki-laki","medicalResult":"No","doctorId":1,"assistantIds":[2],"operationType":"minor","mode":"standard"}))
        .await.assert_status(403);

    let saved_private = app
        .post("/api/ui/medical-records/4/edit")
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"patientName":"Synthetic Private Delta Updated","patientCitizenId":"SYN-CITIZEN-004","patientDob":"2003-04-05","patientGender":"Perempuan","medicalResult":"Private synthetic note","doctorId":1,"assistantIds":[2],"operationType":"minor","mode":"forensic_private"}))
        .await;
    saved_private.assert_ok();
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) AS total FROM forensic_private_record_logs WHERE medical_record_id = 4 AND action = 'edited' AND actor_user_id = 44")
            .scalar::<i64>().await?.unwrap_or_default(),
        2
    );

    app.get("/api/ui/medical-records?mode=standard")
        .acting_as(&user(50, "Synthetic Medic on Leave", "Staff", Some("Medis")))
        .await
        .assert_status(403);

    let bad_date = app
        .get("/api/ui/medical-records?mode=standard&date_from=2026-02-30")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    bad_date.assert_status(422);
    app.get("/api/ui/medical-records?mode=invalid")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await
        .assert_status(422);

    let shared_file = "storage/medical_records/ktp/synthetic-shared-delete.png";
    std::fs::create_dir_all("storage/medical_records/ktp")?;
    std::fs::write(shared_file, b"synthetic shared file")?;
    laravel::db::query!("UPDATE medical_records SET ktp_file_path = {shared_file} WHERE id IN (1, 3)")
        .update()
        .await?;
    app.post("/api/ui/medical-records/1/delete")
        .acting_as(&user(46, "Synthetic Granted Viewer", "Staff", Some("Medis")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"mode":"forensic_private"}))
        .await
        .assert_status(403);
    app.post("/api/ui/medical-records/3/delete")
        .acting_as(&user(43, "Synthetic Standard Medic", "Staff", Some("Medis")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"mode":"standard"}))
        .await
        .assert_status(403);
    app.post("/api/ui/medical-records/5/delete")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"mode":"standard"}))
        .await
        .assert_status(403);
    app.post("/api/ui/medical-records/3/delete")
        .acting_as(&user(50, "Synthetic Medic on Leave", "Staff", Some("Medis")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"mode":"standard"}))
        .await
        .assert_status(403);

    let private_delete = app
        .post("/api/ui/medical-records/1/delete")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"mode":"forensic_private"}))
        .await;
    private_delete.assert_ok();
    assert_eq!(private_delete.json()["success"], true);
    assert!(
        std::path::Path::new(shared_file).exists(),
        "shared attachment remains while another record references it"
    );
    assert_eq!(
        laravel::db::query!(
            "SELECT COUNT(*) AS total FROM medical_record_supporting_images WHERE medical_record_id = 1"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or_default(),
        0
    );
    assert_eq!(
        laravel::db::query!("SELECT notes FROM forensic_private_record_logs WHERE medical_record_id = 1 AND action = 'deleted' AND actor_user_id = 42 ORDER BY id DESC LIMIT 1")
            .scalar::<String>().await?.as_deref(),
        Some("")
    );
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) AS total FROM medical_records WHERE id = 1")
            .scalar::<i64>()
            .await?
            .unwrap_or_default(),
        0
    );
    let standard_delete = app
        .post("/api/ui/medical-records/3/delete")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(serde_json::json!({"mode":"standard"}))
        .await;
    standard_delete.assert_ok();
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) AS total FROM medical_record_assistants WHERE medical_record_id = 3")
            .scalar::<i64>()
            .await?
            .unwrap_or_default(),
        0
    );
    assert!(
        !std::path::Path::new(shared_file).exists(),
        "unreferenced shared attachment is removed after the last record is deleted"
    );
    app.get("/api/ui/medical-records?mode=standard")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

#[laravel::test(app = private_search_test_app)]
async fn private_medical_search_enforces_native_grants_and_owner_scope(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let native = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    native.assert_ok();
    assert_eq!(
        native.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    let native_rows = native.json();
    assert_eq!(native_rows.as_array().unwrap().len(), 3);
    assert_eq!(native_rows[0]["id"], 4);
    assert_eq!(native_rows[2]["patient_citizen_id"], "SYN-CITIZEN-001");

    let programmer = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(48, "Programmer Roxwood", "Staff", None))
        .await;
    programmer.assert_ok();
    assert_eq!(programmer.json().as_array().unwrap().len(), 3);

    let own_only = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .await;
    own_only.assert_ok();
    assert_eq!(own_only.json().as_array().unwrap().len(), 1);
    assert_eq!(own_only.json()[0]["id"], 4);

    let own_private = app
        .get("/ajax/search_private_medical_records.php?q=SYN-PRIVATE")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    assert_eq!(own_private.json().as_array().unwrap().len(), 3);

    let all_grant = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(46, "Synthetic Granted Viewer", "Staff", Some("Medis")))
        .await;
    assert_eq!(all_grant.json().as_array().unwrap().len(), 3);

    let view_all_without_create = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(45, "Synthetic Read Only", "Staff", Some("Medis")))
        .await;
    view_all_without_create.assert_ok();
    assert_eq!(view_all_without_create.json().as_array().unwrap().len(), 3);

    let no_grant = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(47, "Synthetic Unassigned", "Staff", Some("Medis")))
        .await;
    no_grant.assert_status(403);

    let too_short = app
        .get("/ajax/search_private_medical_records.php?q=x")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    too_short.assert_ok();
    assert_eq!(too_short.json(), serde_json::json!([]));

    app.get("/ajax/search_private_medical_records.php?q=synthetic")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}
