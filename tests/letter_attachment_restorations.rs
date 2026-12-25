use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_letter_attachments_require_scoped_director_and_audit(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let director = create!(UserRh {
        full_name: "Letter Restore Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Letter Restore Staff QA",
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
    let parent = db::query!("INSERT INTO incoming_letters (letter_code,institution_name,sender_name,sender_phone,meeting_topic,appointment_date,appointment_time,target_user_id,target_name_snapshot,target_role_snapshot) VALUES ('RESTORE-QA','QA','QA','123','QA','2026-12-18','10:00',{director.id},'QA','Director') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let id = db::query!("INSERT INTO incoming_letter_attachments (incoming_letter_id,file_path,file_name) VALUES ({parent},'storage/surat/qa.txt','qa.txt') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let endpoint = format!("/dashboard/letter-attachments/incoming/{id}/restore");
    app.post(&endpoint)
        .acting_as(&staff)
        .attach("file", Attachment::from_data(b"QA".to_vec(), "qa.txt"))
        .form([("reason", "Archive")])
        .await
        .assert_forbidden();
    app.post(&endpoint)
        .acting_as(&director)
        .attach("file", Attachment::from_data(b"QA".to_vec(), "qa.txt"))
        .form([("reason", "Verified archive")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "letter_attachment_restorations",
        json!({
            "kind":"incoming","attachment_id":id,"original_path":"storage/surat/qa.txt",
            "reason":"Verified archive","restored_by":director.id
        }),
    )
    .await;
    app.get(&format!(
        "/dashboard/letter-registry/incoming/{parent}/attachments/{id}"
    ))
    .acting_as(&director)
    .await
    .assert_ok();
    app.post(&endpoint)
        .acting_as(&director)
        .attach("file", Attachment::from_data(b"QA".to_vec(), "qa.txt"))
        .form([("reason", "Duplicate")])
        .await
        .assert_redirect();
    let count = db::query!("SELECT count(*)::bigint AS count FROM letter_attachment_restorations WHERE kind='incoming' AND attachment_id={id}")
        .select_one().await?.unwrap().try_get::<i64>("count")?;
    assert_eq!(count, 1);
    let scoped = create!(UserRh {
        full_name: "Letter Restore Secretary QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={scoped.id}")
        .statement()
        .await?;
    let record = db::query!("INSERT INTO secretary_file_records (owner_division,file_code,reference_number,title,counterparty_name,document_date,created_by) VALUES ('Executive','RESTORE-FILE-QA','QA','QA','QA','2026-12-18',{director.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let attachment = db::query!("INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name) VALUES ({record},'storage/secretary/qa.txt','qa.txt') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let endpoint = format!("/dashboard/letter-attachments/files/{attachment}/restore");
    app.post(&endpoint)
        .acting_as(&scoped)
        .attach("file", Attachment::from_data(b"QA".to_vec(), "qa.txt"))
        .form([("reason", "Wrong division")])
        .await
        .assert_not_found();
    app.post(&endpoint)
        .acting_as(&director)
        .attach("file", Attachment::from_data(b"QA".to_vec(), "qa.txt"))
        .form([("reason", "Verified archive")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "letter_attachment_restorations",
        json!({
            "kind":"files","attachment_id":attachment,"restored_by":director.id
        }),
    )
    .await;
    Ok(())
}
