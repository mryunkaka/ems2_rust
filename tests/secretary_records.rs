use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn cooperation_kta_is_shared_with_authorized_secretary_access(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let executive = create!(UserRh {
        full_name: "QA KTA Executive",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let secretary = create!(UserRh {
        full_name: "QA KTA Secretary",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={executive.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={secretary.id}")
        .statement()
        .await?;
    let institution = db::query!("INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type) VALUES ('roxwood','QA KTA','daily') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let path = "cooperation-kta/qa.png";
    let record = db::query!("INSERT INTO secretary_file_records (file_code,file_category,title,status,keywords,owner_division,reference_number,counterparty_name,document_date,created_by) VALUES ('QA-KTA','cooperation','QA KTA','draft','ga_cooperation_input','General Affair','-','QA',CURRENT_DATE,{executive.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    db::query!("INSERT INTO general_affair_cooperation_inputs (code,unit_code,cooperation_id,document_at,input_by_name,setting_snapshot,quota_snapshot,medicine_total,status,kta_path) VALUES ('QA-KTA','roxwood',{institution},CURRENT_TIMESTAMP,'QA','{{}}','1x',1,'pending',{path})").statement().await?;
    let attachment = db::query!("INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name,sort_order) VALUES ({record},{path},'KTA',1) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    disk.put(path, b"QA image".as_slice()).await?;
    let url = format!("/dashboard/secretary/files/attachments/{attachment}");
    app.get(&url).acting_as(&executive).await.assert_ok();
    app.get(&url).acting_as(&secretary).await.assert_status(404);
    app.post(&format!("{url}/delete"))
        .acting_as(&executive)
        .await
        .assert_status(409);
    app.post(&format!("/dashboard/secretary/files/{record}/delete"))
        .acting_as(&executive)
        .await
        .assert_status(409);
    disk.assert_exists(path).await;
    Ok(())
}

#[laravel::test]
async fn secretary_preview_respects_division_and_file_type(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Preview Secretary QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Preview Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={other.id}")
        .statement()
        .await?;
    app.post("/dashboard/secretary/files").acting_as(&user)
        .json(json!({"title":"Preview QA","category":"report","status":"draft","reference":"QA","counterpart":"QA","date":"2026-12-17"}))
        .await.assert_redirect();
    let record = db::query!("SELECT id FROM secretary_file_records WHERE title='Preview QA'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    let file = db::query!("INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name,extracted_text) VALUES ({record},'secretary-attachments/qa.txt','qa.txt','QA text') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    disk.put("secretary-attachments/qa.txt", b"QA text".as_slice()).await?;
    let url = format!("/dashboard/secretary/files/attachments/{file}/preview");
    app.get(&url).await.assert_redirect_to("/login");
    app.get(&url).acting_as(&other).await.assert_not_found();
    app.get(&url)
        .acting_as(&user)
        .await
        .assert_json_path("type", "doc")
        .assert_json_path("content", "QA text");
    let legacy = "/ajax/secretary_file_preview.php?path=secretary-attachments%2Fqa.txt";
    app.get(legacy).acting_as(&user).await.assert_json_path("type", "doc");
    app.get(legacy)
        .acting_as(&other)
        .await
        .assert_forbidden()
        .assert_json_path("success", false);
    app.get("/ajax/secretary_file_preview.php")
        .acting_as(&user)
        .await
        .assert_status(400)
        .assert_json_path("message", "Path file tidak valid.");
    app.get("/ajax/secretary_file_preview.php?path=storage%2Fsecretary%2Ffile_records%2Fmissing.pdf")
        .acting_as(&user)
        .await
        .assert_not_found()
        .assert_json_path("message", "File tidak ditemukan.");
    app.get("/ajax/secretary_file_preview.php?path=secretary-attachments%2F..%2Fqa.txt")
        .acting_as(&user)
        .await
        .assert_forbidden();
    db::query!("INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name) VALUES ({record},'storage/secretary/file_records/qa.pdf','Display name.pdf')")
        .statement().await?;
    disk.put("storage/secretary/file_records/qa.pdf", b"synthetic pdf".as_slice())
        .await?;
    let canonical = "/ajax/secretary_file_preview.php?path=storage%2Fsecretary%2Ffile_records%2Fqa.pdf";
    app.get(canonical)
        .acting_as(&user)
        .await
        .assert_json_path("title", "qa.pdf")
        .assert_json_path(
            "src",
            "/ajax/secure_file.php?path=storage%2Fsecretary%2Ffile_records%2Fqa.pdf",
        );
    app.get("/ajax/secure_file.php?path=storage%2Fsecretary%2Ffile_records%2Fqa.pdf")
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/ajax/secure_file.php?path=storage%2Fsecretary%2Ffile_records%2Fqa.pdf")
        .acting_as(&other)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn secretary_records_are_scoped_and_validated(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Secretary QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let secretary = create!(UserRh {
        full_name: "Secretary QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Secretary QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={director.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={secretary.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={staff.id}")
        .statement()
        .await?;
    app.get("/dashboard/secretary/files").await.assert_redirect_to("/login");
    app.get("/dashboard/secretary/files")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SecretaryRecords");
    for (kind, body) in [
        (
            "files",
            json!({"title":"QA File","category":"report","status":"draft","reference":"REF-QA","counterpart":"QA","date":"2026-12-17"}),
        ),
        (
            "visits",
            json!({"title":"QA Visitor","date":"2026-12-17","time":"10:00","status":"scheduled","extra":"QA","scope":"Office","person":secretary.id}),
        ),
        (
            "coordination",
            json!({"title":"QA Coordination","date":"2026-12-17","time":"10:00","status":"scheduled","scope":"Secretary","person":secretary.id}),
        ),
        (
            "confidential",
            json!({"title":"QA Letter","date":"2026-12-17","status":"logged","category":"incoming","scope":"secret","reference":"REF-QA","counterpart":"QA"}),
        ),
    ] {
        let url = format!("/dashboard/secretary/{kind}");
        app.get(&url)
            .acting_as(&secretary)
            .await
            .assert_ok()
            .assert_inertia()
            .component("SecretaryRecords");
        app.post(&url).acting_as(&secretary).json(body).await.assert_redirect();
        app.get(&url).acting_as(&director).await.assert_ok();
    }
    let mut codes = db::query!(
        "SELECT file_code AS code FROM secretary_file_records WHERE title='QA File'
        UNION ALL SELECT agenda_code FROM secretary_visit_agendas WHERE visitor_name='QA Visitor'
        UNION ALL SELECT coordination_code FROM secretary_internal_coordinations WHERE title='QA Coordination'
        UNION ALL SELECT register_code FROM secretary_confidential_letters WHERE subject='QA Letter'"
    )
    .select()
    .await?
    .into_iter()
    .map(|row| row.try_get::<String>("code"))
    .collect::<Result<Vec<_>, _>>()?;
    codes.sort();
    assert_eq!(
        codes,
        [
            "001/AGD-SR/RH/XII/2026",
            "001/KOR-SEC/RH/XII/2026",
            "001/LPR-QA/RH/XII/2026",
            "001/SMR-QA/RH/XII/2026"
        ]
    );
    app.get("/dashboard/letter-code?kind=files&date=2026-12-17&institution=QA&category=report")
        .acting_as(&staff)
        .await
        .assert_ok();
    app.post("/dashboard/secretary/files")
        .acting_as(&secretary)
        .json(json!({"title":"Invalid","category":"unknown","status":"draft"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_secretary_actions_save_update_status_and_delete(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Secretary Legacy QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={user.id}")
        .statement()
        .await?;
    let path = "/dashboard/secretary_action.php";
    app.post(path)
        .acting_as(&user)
        .json(json!({
            "action":"save_file_record","file_category":"report","reference_number":"QA-SECRETARY-1",
            "title":"Laporan QA","counterparty_name":"Unit QA","document_date":"2026-12-19","status":"draft"
        }))
        .await
        .assert_redirect();
    let id = db::query!("SELECT id FROM secretary_file_records WHERE file_code='QA-SECRETARY-1'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&user)
        .json(json!({
            "action":"edit_file_record","record_id":id,"file_category":"report","reference_number":"QA-SECRETARY-1",
            "title":"Laporan diperbarui","counterparty_name":"Unit QA","document_date":"2026-12-19","status":"review"
        }))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&user)
        .json(json!({
            "action":"update_file_record_status","record_id":id,"status":"active"
        }))
        .await
        .assert_redirect();
    let row = db::query!("SELECT title,status FROM secretary_file_records WHERE id={id}")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<String>("title")?, "Laporan diperbarui");
    assert_eq!(row.try_get::<String>("status")?, "active");
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"delete_file_record","record_id":id}))
        .await
        .assert_redirect();
    assert!(
        db::query!("SELECT id FROM secretary_file_records WHERE id={id}")
            .select_one()
            .await?
            .is_none()
    );
    Ok(())
}

#[laravel::test]
async fn legacy_secretary_visits_coordination_and_confidential_actions(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Secretary Workflow QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={user.id}")
        .statement()
        .await?;
    let path = "/dashboard/secretary_action.php";
    app.post(path)
        .acting_as(&user)
        .json(json!({
            "action":"save_visit_agenda","agenda_code":"QA-VISIT","visitor_name":"Tamu QA",
            "origin_name":"Unit QA","visit_purpose":"Koordinasi","visit_date":"2026-12-19",
            "visit_time":"09:30","location":"Ruang QA","pic_user_id":user.id
        }))
        .await
        .assert_redirect();
    let visit = db::query!("SELECT id FROM secretary_visit_agendas WHERE agenda_code='QA-VISIT'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"update_visit_status","agenda_id":visit,"status":"completed"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"delete_visit_agenda","agenda_id":visit}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&user)
        .json(json!({
            "action":"save_internal_coordination","coordination_code":"QA-COORD","title":"Rapat QA",
            "division_scope":"Secretary","host_user_id":user.id,"coordination_date":"2026-12-19","start_time":"10:00"
        }))
        .await
        .assert_redirect();
    let coordination = db::query!("SELECT id FROM secretary_internal_coordinations WHERE coordination_code='QA-COORD'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"update_coordination_status","coordination_id":coordination,"status":"done"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"delete_internal_coordination","coordination_id":coordination}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&user)
        .json(json!({
            "action":"save_confidential_letter","register_code":"QA-LETTER","reference_number":"QA-REF",
            "subject":"Surat QA","counterparty_name":"Unit QA","letter_date":"2026-12-19"
        }))
        .await
        .assert_redirect();
    let letter = db::query!("SELECT id FROM secretary_confidential_letters WHERE register_code='QA-LETTER'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"update_confidential_status","letter_id":letter,"status":"sealed"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"delete_confidential_letter","letter_id":letter}))
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn legacy_secretary_rejects_other_divisions_and_invalid_status(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Secretary Access QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Unknown Division' WHERE id={user.id}")
        .statement()
        .await?;
    let path = "/dashboard/secretary_action.php";
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"delete_visit_agenda","agenda_id":1}))
        .await
        .assert_forbidden();
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={user.id}")
        .statement()
        .await?;
    app.post(path)
        .acting_as(&user)
        .json(json!({"action":"update_visit_status","agenda_id":1,"status":"invalid"}))
        .await
        .assert_status(422);
    app.post(path)
        .json(json!({"action":"delete_visit_agenda","agenda_id":1}))
        .await
        .assert_status(401);
    Ok(())
}

#[laravel::test]
async fn legacy_secretary_attachments_are_validated_and_saved_atomically(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Secretary Attachment QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={user.id}")
        .statement()
        .await?;
    let fields = [
        ("action", "save_file_record"),
        ("file_category", "report"),
        ("reference_number", "QA-ATTACH"),
        ("title", "Lampiran QA"),
        ("counterparty_name", "Unit QA"),
        ("document_date", "2026-12-19"),
    ];
    let path = "/dashboard/secretary_action.php";
    app.post(path)
        .acting_as(&user)
        .attach("attachments[]", Attachment::fake_image("scan.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect();
    assert!(
        db::query!("SELECT id FROM secretary_file_records WHERE file_code='QA-ATTACH'")
            .select_one()
            .await?
            .is_none()
    );
    let mut with_content = fields.to_vec();
    with_content.push(("attachment_content", "Isi dokumen QA"));
    app.post(path)
        .acting_as(&user)
        .attach("attachments[]", Attachment::fake_image("scan.png", 32, 32))
        .attach(
            "attachments[]",
            Attachment::from_data(b"%PDF-1.4 QA".to_vec(), "report.pdf"),
        )
        .form(with_content)
        .await
        .assert_redirect();
    let record = db::query!("SELECT id FROM secretary_file_records WHERE file_code='QA-ATTACH'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    let attachments = db::query!("SELECT file_name,sort_order,extracted_text FROM secretary_file_record_attachments WHERE record_id={record} ORDER BY sort_order").select().await?;
    assert_eq!(attachments.len(), 2);
    assert_eq!(attachments[0].try_get::<i32>("sort_order")?, 1);
    assert_eq!(attachments[1].try_get::<i32>("sort_order")?, 2);
    assert_eq!(attachments[0].try_get::<String>("extracted_text")?, "Isi dokumen QA");
    Ok(())
}

#[laravel::test]
async fn medical_staff_can_manage_only_their_division_registry(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Medical Registry QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={user.id}")
        .statement()
        .await?;
    let other = db::query!("INSERT INTO secretary_file_records (file_code,file_category,title,status,owner_division,reference_number,counterparty_name,document_date,created_by) VALUES ('QA-OTHER','report','Other QA','draft','Secretary','REF','QA',CURRENT_DATE,{user.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    app.post("/dashboard/secretary/files").acting_as(&user)
        .json(json!({"title":"Medical QA","category":"report","status":"draft","reference":"REF-QA","counterpart":"QA","date":"2026-12-17"}))
        .await.assert_redirect();
    let row = db::query!("SELECT owner_division FROM secretary_file_records WHERE title='Medical QA'")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<String>("owner_division")?, "Medis");
    let record = db::query!("SELECT id FROM secretary_file_records WHERE title='Medical QA'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    let attachment = db::query!("INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name,extracted_text) VALUES ({record},'secretary-attachments/medical-qa.txt','medical-qa.txt','QA text') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    disk.put("secretary-attachments/medical-qa.txt", b"QA text".as_slice())
        .await?;
    app.get(&format!("/dashboard/secretary/files/attachments/{attachment}/preview"))
        .acting_as(&user)
        .await
        .assert_json_path("content", "QA text");
    app.get("/ajax/secretary_file_preview.php?path=secretary-attachments%2Fmedical-qa.txt")
        .acting_as(&user)
        .await
        .assert_json_path("content", "QA text");
    app.post(&format!("/dashboard/secretary/files/{other}/delete"))
        .acting_as(&user)
        .await
        .assert_status(404);
    assert!(
        db::query!("SELECT id FROM secretary_file_records WHERE id={other}")
            .select_one()
            .await?
            .is_some()
    );
    Ok(())
}
