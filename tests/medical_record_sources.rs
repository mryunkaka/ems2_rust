use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn source_record_displays_structured_clinical_fields_without_html(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Structured Source QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots
        (unit_code,source_id,record_code,source_created_at,data) VALUES
        ('roxwood',901,'MR-STRUCTURED-QA',CURRENT_TIMESTAMP,jsonb_build_object(
          'cells',jsonb_build_array('Today','MR-STRUCTURED-QA','Patient QA','Civilian','QA1'),
          'report_html','', 'clinical_fields',jsonb_build_object('remote_diagnosis','Diagnosis QA'))) "
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-records/source/901")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecordSource")
        .equals("sections.0.fields.1.1", "Diagnosis QA");
    Ok(())
}

#[laravel::test]
async fn source_record_date_filters_match_the_main_list(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Source Date QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots
         (unit_code,source_id,record_code,source_created_at,data) VALUES
         ('roxwood',801,'MR-OLD-QA','2001-04-28',jsonb_build_object('cells',jsonb_build_array('28/04/2001 10:00','MR-OLD-QA','QA Old','Civilian','QA-OLD'))),
         ('roxwood',802,'MR-NEW-QA',CURRENT_TIMESTAMP,jsonb_build_object('cells',jsonb_build_array('Today','MR-NEW-QA','QA New','Civilian','QA-NEW')))"
    ).statement().await?;
    app.get("/dashboard/medical-records/source")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("default_period", true)
        .equals("records.0.code", "MR-NEW-QA");
    app.get("/dashboard/medical-records/source?search=&from=&to=")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("default_period", false)
        .equals("records.1.code", "MR-OLD-QA");
    app.get("/dashboard/medical-records/source?from=2001-04-30&to=2001-04-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("from", "2001-04-01")
        .equals("to", "2001-04-30")
        .equals("records.0.code", "MR-OLD-QA");
    app.get("/dashboard/medical-records/source?from=invalid&to=invalid")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("from", "")
        .equals("to", "");
    Ok(())
}

#[laravel::test]
async fn generated_clinical_reports_display_local_fields_and_saved_medications(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Clinical Display QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let sections: &[(&str, &[(&str, &str)])] = &[
        (
            "ANAMNESIS &amp; RIWAYAT KESEHATAN",
            &[
                ("Anamnesis / Keluhan Utama", "Keluhan lokal"),
                ("Diagnosis Utama", "-"),
                ("Riwayat Penyakit Dahulu", "-"),
                ("Riwayat Penyakit Keluarga", "-"),
                ("Riwayat Alergi", "-"),
                ("Riwayat Pengobatan", "-"),
            ],
        ),
        (
            "PEMERIKSAAN FISIK &amp; TANDA VITAL",
            &[
                ("Keadaan Umum", "-"),
                ("Kesadaran / GCS", "-"),
                ("Tekanan Darah", "-"),
                ("Nadi", "-"),
                ("Respirasi (RR)", "-"),
                ("Suhu", "36.5"),
                ("Saturasi O2", "-"),
            ],
        ),
        (
            "TINDAKAN / OPERASI",
            &[
                ("Nama Tindakan", "-"),
                ("Waktu Mulai", "-"),
                ("Waktu Selesai", "-"),
                ("Langkah-Langkah Tindakan", "-"),
                ("Hasil Operasi", "-"),
            ],
        ),
        (
            "ANESTESI, OBAT, DAN PEMULIHAN",
            &[
                ("Jenis Anestesi", "-"),
                ("Petugas Anestesi", "-"),
                ("Obat Pra-Operasi", "-"),
                ("Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)", "-"),
                ("Aldrete Score", "10"),
            ],
        ),
        (
            "PENUNJANG DAN SARAN",
            &[
                ("Hasil Laboratorium", "-"),
                ("Hasil Radiologi / X-Ray", "-"),
                ("Obat-Obatan Post Operasi", "Obat A<br />\nObat B"),
                ("Saran dan Anjuran Dokter", "-"),
            ],
        ),
    ];
    let mut report = String::from("<h1>REKAM MEDIS MEDICAL CENTER</h1>");
    for (heading, fields) in sections {
        report.push_str(&format!("<h2>{heading}</h2>"));
        for (label, value) in *fields {
            report.push_str(&format!("<p><strong>{label}:</strong> {value}</p>"));
        }
    }
    let id: i32 = db::query!(
        r#"INSERT INTO medical_records
      (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,
       doctor_id,source_provider,remote_anamnesis,remote_temperature,remote_aldrete,
       patient_blood_type,remote_medical_details_json)
      VALUES ('MR-CLINICAL-DISPLAY','Patient QA','CID-QA',{report},
        'standard','minor',{user.id},'medical_center','Keluhan lokal','36.5','10','O+',
        jsonb_build_object('obat_obatan',jsonb_build_array('Obat A','Obat B'))::text) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.clinical_sections.0.fields.0.1", "Keluhan lokal")
        .equals("record.clinical_sections.1.fields.5.1", "36.5")
        .equals("record.clinical_sections.1.fields.7.1", "O+")
        .equals("record.clinical_sections.3.fields.4.1", "10")
        .equals("record.clinical_sections.4.fields.3.1", "Obat A\nObat B");
    db::query!("UPDATE medical_records SET medical_result_html='<h1>REKAM MEDIS MEDICAL CENTER</h1><p>Catatan diedit</p>' WHERE id={id}")
        .statement().await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.clinical_sections", json!([]));
    db::query!("UPDATE medical_records SET source_provider='ems2',medical_result_html='' WHERE id={id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.clinical_sections.0.fields.0.1", "Keluhan lokal");
    Ok(())
}

#[laravel::test]
async fn main_record_list_includes_unmatched_source_snapshots_with_unit_scope(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Snapshot List QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
        VALUES ('roxwood',501,'MR-SOURCE-QA',CURRENT_TIMESTAMP,
          jsonb_build_object('cells',jsonb_build_array('date','MR-SOURCE-QA','Snapshot Patient','Civilian','CID-QA','Perempuan','Doctor QA','Assistant QA','Creator QA Input dokumen','Mayor Surgery'))),
          ('alta',502,'MR-OTHER-QA',CURRENT_TIMESTAMP,
          jsonb_build_object('cells',jsonb_build_array('date','MR-OTHER-QA','Other Patient','Civilian','CID-OTHER')))")
        .statement().await?;
    app.get("/dashboard/medical-records?search=Snapshot%20Patient&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecords")
        .equals("records.0.source_id", 501)
        .equals("records.0.record_code", "MR-SOURCE-QA")
        .equals("records.0.can_modify", false);
    app.get("/dashboard/medical-records?search=Other%20Patient&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records", json!([]));
    let director = create!(UserRh {
        full_name: "Snapshot Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/medical-records?search=Other%20Patient&unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records", json!([]));
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-records?search=Other%20Patient&unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.source_id", 502);
    app.get("/dashboard/medical-records/source/502?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecordSource");
    db::query!("INSERT INTO medical_records (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id)
        VALUES ('MR-SOURCE-QA','Snapshot Patient','CID-QA','Local report','standard','major',{user.id})")
        .statement().await?;
    app.get("/dashboard/medical-records?search=Snapshot%20Patient")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.source_id", serde_json::Value::Null);
    Ok(())
}

#[laravel::test]
async fn clinical_source_differences_preserve_local_records(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Clinical QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row = db::query!(
        "INSERT INTO medical_records
         (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id,source_provider,remote_anamnesis)
         VALUES ('MR-DIFF-QA','Patient QA','CID-QA','Local report','standard','minor',{user.id},'medical_center','Local note') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let id: i32 = row.try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
         VALUES ('roxwood',104,'MR-DIFF-QA',CURRENT_TIMESTAMP,
         jsonb_build_object('cells',jsonb_build_array('date','MR-DIFF-QA','Patient QA','Civilian','CID-QA'),
          'blocks',jsonb_build_array(jsonb_build_array('Anamnesis / Keluhan Utama','Source note'))))"
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.source.differences.0.label", "Anamnesis / Keluhan Utama")
        .equals("record.source.differences.0.local", "Local note")
        .equals("record.source.differences.0.source", "Source note");
    Ok(())
}

#[laravel::test]
async fn medical_record_sources_are_scoped_and_hide_storage_paths(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Source QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots
        (unit_code,source_id,record_code,source_created_at,data)
        VALUES ('roxwood',101,'MR-QA',CURRENT_TIMESTAMP,
          jsonb_build_object('cells',jsonb_build_array('01/01/2026 10:00','MR-QA','Patient QA','Civilian','CID-QA'),
            'report_html','<p>Report</p><script>alert(1)</script>',
            'attachments',jsonb_build_array(jsonb_build_object('label','KTP','status','copied','path','medical_records/source/qa.jpg')))),
        ('alta',102,'MR-OTHER',CURRENT_TIMESTAMP,
          jsonb_build_object('cells',jsonb_build_array('01/01/2026 10:00','MR-OTHER','Other','Civilian','CID-OTHER')))"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-records/source")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/medical-records/source?search=Patient&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecordSources")
        .equals("unit", "roxwood")
        .equals("records.0.code", "MR-QA");
    app.get("/dashboard/medical-records/source/101")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecordSource")
        .equals("detail.report_html", "<p>Report</p>");
    app.get("/dashboard/medical-records/source/102?unit=alta")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/dashboard/medical-records/source/102/documents/0?unit=alta")
        .acting_as(&user)
        .await
        .assert_not_found();
    db::query!(
        "UPDATE medical_record_source_snapshots SET identity_conflict=true WHERE unit_code='roxwood' AND source_id=101"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-records/source?search=MR-QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records", json!([]));
    app.get("/dashboard/medical-records?search=MR-QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records", json!([]));
    app.get("/dashboard/medical-records/source/101")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/dashboard/medical-records/source/101/documents/0")
        .acting_as(&user)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn matched_record_shows_structured_source_fields(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Structured Source QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row = db::query!(
        "INSERT INTO medical_records
         (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id)
         VALUES ('MR-STRUCT-QA','Patient QA','CID-QA','Report','standard','minor',{user.id}) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let id: i32 = row.try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
         VALUES ('roxwood',103,'MR-STRUCT-QA',CURRENT_TIMESTAMP,
         jsonb_build_object('cells',jsonb_build_array('date','MR-STRUCT-QA','Patient QA','Civilian','CID-QA'),
          'blocks',jsonb_build_array(jsonb_build_array('Aldrete','9'))))"
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecord")
        .equals("record.source.id", 103)
        .equals("record.source.sections.0.0", "Aldrete")
        .equals("record.source.sections.0.1", "9");
    Ok(())
}

#[laravel::test]
async fn structured_display_only_matches_unchanged_local_report(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Structured Display QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row = db::query!(
        "INSERT INTO medical_records
         (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id)
         VALUES ('MR-STRUCT-DISPLAY','Patient QA','CID-DISPLAY','<h2>Diagnosis</h2><p>A &amp; B</p>','standard','minor',{user.id}) RETURNING id"
    ).select_one().await?.unwrap();
    let id: i32 = row.try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
         VALUES ('roxwood',104,'MR-STRUCT-DISPLAY',CURRENT_TIMESTAMP,
         jsonb_build_object('cells',jsonb_build_array('date','MR-STRUCT-DISPLAY','Patient QA','Civilian','CID-DISPLAY'),
           'blocks',jsonb_build_array(jsonb_build_array('Diagnosis','A & B'))))"
    )
    .statement()
    .await?;
    let path = format!("/dashboard/medical-records/{id}");
    app.get(&path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.source.matches_local_report", true);
    db::query!("UPDATE medical_records SET medical_result_html='<p>Updated report</p>' WHERE id={id}")
        .statement()
        .await?;
    app.get(&path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.source.matches_local_report", false)
        .equals("record.medical_result_html", "<p>Updated report</p>");
    Ok(())
}

#[laravel::test]
async fn legacy_structured_fields_match_aliases_and_preserve_local_edits(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Legacy Structured QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row = db::query!(
        "INSERT INTO medical_records
         (record_code,patient_name,patient_citizen_id,medical_result_html,patient_blood_type,visibility_scope,operasi_type,doctor_id)
         VALUES ('MR-LEGACY-QA','Patient QA','CID-LEGACY','<h1>REKAM MEDIS MEDICAL CENTER</h1><p><strong>Suhu:</strong> 37</p><p><strong>Aldrete Score:</strong> A &amp; B<br>9</p>','O+','standard','minor',{user.id}) RETURNING id"
    ).select_one().await?.unwrap();
    let id: i32 = row.try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
         VALUES ('roxwood',105,'MR-LEGACY-QA',CURRENT_TIMESTAMP,
         jsonb_build_object('cells',jsonb_build_array('date','MR-LEGACY-QA','Patient QA','Civilian','CID-LEGACY'),
          'info',jsonb_build_array(jsonb_build_array('a',''),jsonb_build_array('b',''),jsonb_build_array('c',''),jsonb_build_array('d',''),jsonb_build_array('e',''),jsonb_build_array('f',''),jsonb_build_array('g',''),jsonb_build_array('Suhu Body','37'),jsonb_build_array('Golongan Darah','O+')),
          'blocks',jsonb_build_array(jsonb_build_array('SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)','A & B 9'))))"
    ).statement().await?;
    let path = format!("/dashboard/medical-records/{id}");
    app.get(&path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.source.matches_legacy_fields", true);
    db::query!("UPDATE medical_records SET medical_result_html='<h1>REKAM MEDIS MEDICAL CENTER</h1><p><strong>Suhu:</strong> 38</p>' WHERE id={id}")
        .statement().await?;
    app.get(&path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.source.matches_legacy_fields", false);
    Ok(())
}

#[laravel::test]
async fn missing_source_attachments_can_be_restored_with_audit(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let director = create!(UserRh {
        full_name: "Restoration Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Restoration Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(r#"INSERT INTO medical_record_source_snapshots
        (unit_code,source_id,record_code,source_created_at,data)
        VALUES ('roxwood',901,'MR-RESTORE-QA',CURRENT_TIMESTAMP,
        jsonb_build_object('cells',jsonb_build_array('date','MR-RESTORE-QA','Patient','Civilian','CID'),
          'attachments',jsonb_build_array(jsonb_build_object('label','KTP','status','http_404','path',NULL)),
          'document_groups',jsonb_build_array(jsonb_build_object('label','KTP','urls',jsonb_build_array('/ajax/secure_file.php?path=storage/medical_records/qa.png')))))"#)
        .statement().await?;
    let endpoint = "/dashboard/medical-records/source/901/documents/0/restore";
    app.post(endpoint)
        .acting_as(&staff)
        .attach("file", Attachment::fake_image("qa.png", 32, 32))
        .form([("reason", "Recovered from authorized archive")])
        .await
        .assert_forbidden();
    app.post(endpoint)
        .acting_as(&director)
        .attach("file", Attachment::fake_image("qa.png", 32, 32))
        .form([("reason", "Recovered from authorized archive")])
        .await
        .assert_redirect();
    app.assert_database_has("medical_source_attachment_restorations",
        json!({"source_id":901,"unit_code":"roxwood","restored_by":director.id,"reason":"Recovered from authorized archive"})).await;
    app.get("/dashboard/medical-records/source/901")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("detail.attachments.0.restored", true);
    app.get("/dashboard/medical-records/source/901/documents/0")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/medical-records/source/901/documents/0?unit=alta")
        .acting_as(&staff)
        .await
        .assert_ok();
    app.post(endpoint)
        .acting_as(&director)
        .attach("file", Attachment::fake_image("qa.png", 32, 32))
        .form([("reason", "Duplicate")])
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn missing_citizen_markers_match_only_the_same_record(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Missing Citizen QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO medical_records
        (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id)
        VALUES ('MR-MISSING-QA','Missing Patient QA',NULL,'Local report','standard','minor',{user.id}),
               ('MR-DIFFERENT-QA','Different Patient QA','CID-ONE','Local report','standard','minor',{user.id})"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
        VALUES ('roxwood',701,'MR-MISSING-QA',CURRENT_TIMESTAMP,
          jsonb_build_object('cells',jsonb_build_array('date','MR-MISSING-QA','Missing Patient QA','Civilian','—'))),
               ('roxwood',702,'MR-DIFFERENT-QA',CURRENT_TIMESTAMP,
          jsonb_build_object('cells',jsonb_build_array('date','MR-DIFFERENT-QA','Different Patient QA','Civilian','CID-TWO')))")
        .statement().await?;
    app.get("/dashboard/medical-records?search=Missing%20Patient%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.source_id", serde_json::Value::Null)
        .missing("records.1");
    app.get("/dashboard/medical-records?search=CID-TWO")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.source_id", 702)
        .missing("records.1");
    app.get("/dashboard/medical-records?search=CID-ONE")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.source_id", serde_json::Value::Null)
        .missing("records.1");
    Ok(())
}

#[laravel::test]
async fn edited_imported_report_keeps_separate_clinical_fields(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Supplemental Clinical QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(
        r#"INSERT INTO medical_records
        (record_code,patient_name,medical_result_html,visibility_scope,operasi_type,
         doctor_id,source_provider,remote_anamnesis)
        VALUES ('MR-SUPPLEMENT-QA','Patient QA','<p>Catatan lokal</p>','standard','minor',
                {user.id},'medical_center','Keluhan terpisah') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecord")
        .equals("record.medical_result_html", "<p>Catatan lokal</p>")
        .equals(
            "record.supplementary_clinical_sections.0.fields.0.1",
            "Keluhan terpisah",
        );
    Ok(())
}
