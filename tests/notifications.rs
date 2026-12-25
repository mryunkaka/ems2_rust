use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn inbox_limits_each_source_and_counts_only_displayed_unread(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Inbox Bounds QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i64;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO meeting_minutes(minutes_code,meeting_title,meeting_date,meeting_time,
        division_scope,participants,summary,created_by,created_at)
        SELECT 'QA-BOUNDS-' || n, 'Meeting ' || n, CURRENT_DATE, '10:00', 'All Divisi', 'QA', 'Summary',
          {id}, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 hour' - n * INTERVAL '1 second'
        FROM generate_series(1,25) n"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO user_inbox(user_id,title,message,is_read,created_at)
        VALUES ({id},'Recent 1','QA',1,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
               ({id},'Recent 2','QA',1,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_count_at("items", 22)
        .assert_json_fragment(json!({"unread": 20}));
    db::query!(
        r#"INSERT INTO user_inbox(user_id,title,message,is_read,created_at)
        SELECT {id}, 'New ' || n, 'QA', 1,
          (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + n * INTERVAL '1 second'
        FROM generate_series(1,30) n"#
    )
    .statement()
    .await?;
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_count_at("items", 30)
        .assert_json_fragment(json!({"unread": 0}));
    app.post("/notifications/read-all")
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect();
    let count = db::query!("SELECT COUNT(*) AS count FROM user_inbox_state WHERE user_id={id} AND item_type='meeting_minutes' AND is_read=1")
        .select_one().await?.unwrap().try_get::<i64>("count")?;
    assert_eq!(count, 25);
    app.post("/notifications/delete-all")
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect();
    app.post("/notifications/read-all")
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect();
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_count_at("items", 0)
        .assert_json_fragment(json!({"unread": 0}));
    let deleted = db::query!("SELECT COUNT(*) AS count FROM user_inbox_state WHERE user_id={id} AND item_type='meeting_minutes' AND is_deleted=1")
        .select_one().await?.unwrap().try_get::<i64>("count")?;
    assert_eq!(deleted, 25);
    Ok(())
}

#[laravel::test]
async fn legacy_inbox_normalizes_badges_and_limits_requests_per_account(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Inbox Limit QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Inbox Limit Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO user_inbox(user_id,title,message,type) VALUES ({user.id},'Birthday QA','QA',' BIRTHDAY_EVENING ')"
    )
    .statement()
    .await?;
    app.get("/actions/get_inbox.php")
        .acting_as(&user)
        .await
        .assert_json_fragment(json!({"title":"Birthday QA","badge":"ULANG TAHUN"}));
    for _ in 1..30 {
        app.get("/actions/get_inbox.php").acting_as(&user).await.assert_ok();
    }
    app.get("/actions/get_inbox.php")
        .acting_as(&user)
        .await
        .assert_status(429);
    app.get("/actions/get_inbox.php").acting_as(&other).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn deleting_imported_notification_keeps_source_tombstone(app: Application) -> laravel::Result<()> {
    use app::models::UserRh;
    use laravel::db;
    use laravel::model::create;
    let user = create!(UserRh {
        full_name: "Inbox Import QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    let id =
        db::query!("INSERT INTO user_inbox(user_id,title,message) VALUES ({user.id},'Imported QA','QA') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i32>("id")?;
    db::query!("INSERT INTO ems2_inbox_imports(source_id,inbox_id) VALUES (987654321,{id})")
        .statement()
        .await?;
    app.post(&format!("/notifications/items/user_inbox/{id}/delete"))
        .acting_as(&user)
        .await
        .assert_redirect();
    let row = db::query!("SELECT inbox_id FROM ems2_inbox_imports WHERE source_id=987654321")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<Option<i32>>("inbox_id")?, None);
    Ok(())
}

#[laravel::test]
async fn inbox_combines_scoped_letters_and_personal_messages(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Inbox Executive",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Inbox Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let user_id = user.id as i64;
    let other_id = other.id as i64;
    db::query!("UPDATE user_rh SET division = 'Executive' WHERE id = {user_id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division = 'Secretary' WHERE id = {other_id}")
        .statement()
        .await?;
    db::query!("INSERT INTO user_inbox (user_id,title,message) VALUES ({user_id},'Personal QA','Message'),({other_id},'Other QA','Private')")
        .statement().await?;
    let letter = db::query!(
        r#"INSERT INTO incoming_letters (letter_code,institution_name,sender_name,sender_phone,meeting_topic,
        appointment_date,appointment_time,division_scope,target_user_id,target_name_snapshot,target_role_snapshot)
        VALUES ('QA-L1','QA','QA','123','Topic','2026-09-06','12:00','Executive',{other_id},'QA','Staff') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    let hidden = db::query!(r#"INSERT INTO incoming_letters (letter_code,institution_name,sender_name,sender_phone,meeting_topic,
        appointment_date,appointment_time,division_scope,target_user_id,target_name_snapshot,target_role_snapshot)
        VALUES ('QA-L2','QA','QA','123','Hidden','2026-09-06','12:00','Secretary',{other_id},'QA','Staff') RETURNING id"#)
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let minutes = db::query!(
        r#"INSERT INTO meeting_minutes (minutes_code,meeting_title,meeting_date,meeting_time,
        division_scope,participants,summary,created_by) VALUES ('QA-M1','QA meeting','2026-09-06','12:00',
        'All Divisi','QA','Summary',{other_id}) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"unread": 3}))
        .assert_json_fragment(json!({"source_type": "incoming_letter", "id": letter}))
        .assert_json_fragment(json!({"source_type": "meeting_minutes", "id": minutes}));
    app.post(&format!("/notifications/items/incoming_letter/{hidden}/read"))
        .acting_as(&user)
        .await
        .assert_status(404);
    app.post(&format!("/notifications/items/incoming_letter/{letter}/read"))
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"unread": 2}));
    app.post(&format!("/notifications/items/meeting_minutes/{minutes}/delete"))
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"unread": 1}));
    app.post("/notifications/read-all")
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"unread": 0}));
    app.post("/notifications/delete-all")
        .from("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"unread": 0, "items": []}));
    app.get("/notifications")
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"source_type": "user_inbox", "title": "Other QA"}));
    Ok(())
}

#[laravel::test]
async fn legacy_inbox_actions_preserve_ownership_and_return_json(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Legacy Inbox",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Other Inbox",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO user_inbox(user_id,title,message,type) VALUES ({user.id},'QA birthday','<script>test</script>','birthday_evening') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let other_id = db::query!(
        "INSERT INTO user_inbox(user_id,title,message) VALUES ({other.id},'QA private','Private') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    app.get("/actions/get_inbox.php").await.assert_redirect_to("/login");
    app.get("/actions/get_inbox.php")
        .acting_as(&user)
        .await
        .assert_json_path("unread", 1)
        .assert_json_path("items.0.badge", "ULANG TAHUN")
        .assert_json_path("items.0.message", "&lt;script&gt;test&lt;/script&gt;");
    let other_id = other_id.to_string();
    app.post("/actions/delete_inbox.php")
        .acting_as(&user)
        .form([("item_id", other_id.as_str()), ("source_type", "user_inbox")])
        .await
        .assert_json_path("success", false);
    let id = id.to_string();
    app.post("/actions/read_inbox.php")
        .acting_as(&user)
        .form([("item_id", id.as_str()), ("source_type", "user_inbox")])
        .await
        .assert_json_path("success", true);
    app.get("/actions/get_inbox.php")
        .acting_as(&user)
        .await
        .assert_json_path("unread", 0);
    app.post("/actions/delete_inbox.php")
        .acting_as(&user)
        .form([("bulk_action", "delete_all")])
        .await
        .assert_json_path("success", true);
    app.get("/actions/get_inbox.php")
        .acting_as(&other)
        .await
        .assert_json_path("unread", 1);
    Ok(())
}

#[laravel::test]
async fn inbox_details_and_attachments_require_visible_parent(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    laravel::storage::disk("local")?
        .put("letter-registry/qa-inbox.txt", b"QA attachment")
        .await?;
    let viewer = create!(UserRh {
        full_name: "QA Inbox Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "QA Inbox Outsider",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={viewer.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={outsider.id}")
        .statement()
        .await?;
    let parent = db::query!("INSERT INTO incoming_letters (letter_code,institution_name,sender_name,sender_phone,meeting_topic,appointment_date,appointment_time,division_scope,target_user_id,target_name_snapshot,target_role_snapshot) VALUES ('QA-DETAIL','QA','Sender','123','Agenda','2026-12-19','10:00','Executive',{viewer.id},'QA','Staff') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let file = db::query!("INSERT INTO incoming_letter_attachments (incoming_letter_id,file_path,file_name) VALUES ({parent},'letter-registry/qa-inbox.txt','qa.txt') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let unsafe_file = db::query!("INSERT INTO incoming_letter_attachments (incoming_letter_id,file_path,file_name) VALUES ({parent},'letter-registry/../private.txt','unsafe.txt') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let detail = format!("/notifications/items/incoming_letter/{parent}");
    let download = format!("{detail}/attachments/{file}");
    app.get(&detail)
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_json_path("attachments.0.name", "qa.txt");
    app.get(&download).acting_as(&viewer).await.assert_ok();
    app.get(&detail).acting_as(&outsider).await.assert_not_found();
    app.get(&download).acting_as(&outsider).await.assert_not_found();
    app.get(&format!("{detail}/attachments/{unsafe_file}"))
        .acting_as(&viewer)
        .await
        .assert_not_found();
    let minutes = db::query!("INSERT INTO meeting_minutes (minutes_code,meeting_title,meeting_date,meeting_time,division_scope,participants,summary,decisions,follow_up,created_by) VALUES ('QA-DETAIL-M','QA meeting','2026-12-19','10:00','Executive','QA people','Summary','Decision','Follow up',{viewer.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let minutes_detail = format!("/notifications/items/meeting_minutes/{minutes}");
    app.get(&minutes_detail)
        .acting_as(&viewer)
        .await
        .assert_json_fragment(json!(["Keputusan", "Decision"]));
    app.get(&minutes_detail).acting_as(&outsider).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn inbox_retention_and_division_follow_legacy_rules(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Inbox Retention QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = user.id as i64;
    db::query!("UPDATE user_rh SET division='Divisi Executive' WHERE id={id}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO user_inbox(user_id,title,message,type,created_at)
        VALUES ({id},'Recent','QA','system',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
        ({id},'Old protected','QA','disciplinary_case',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '40 days'),
        ({id},'Old hidden','QA','system',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '40 days'),
        ({id},'Old read','QA','system',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '20 days')"#)
        .statement().await?;
    db::query!(
        r#"INSERT INTO meeting_minutes(minutes_code,meeting_title,meeting_date,meeting_time,
        division_scope,participants,summary,created_by,created_at)
        VALUES ('QA-R1','Management old','2026-09-06','12:00','All Divisi Manajemen','QA','Summary',{id},
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '20 days'),
        ('QA-R2','Other division','2026-09-06','12:00','Medis','QA','Summary',{id},CURRENT_TIMESTAMP)"#
    )
    .statement()
    .await?;
    app.get("/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"unread": 1}))
        .assert_json_fragment(json!({"title": "Old protected", "unread": false}))
        .assert_json_fragment(json!({"title": "Old read", "unread": false}))
        .assert_json_fragment(json!({"title": "Notulen: Management old", "unread": false}));
    let retained = db::query!("SELECT COUNT(*) AS count FROM user_inbox WHERE user_id={id} AND title='Old hidden'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("count")?;
    assert_eq!(retained, 1);
    let hidden = db::query!("SELECT id FROM user_inbox WHERE user_id={id} AND title='Old hidden'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(&format!("/notifications/items/user_inbox/{hidden}/read"))
        .acting_as(&user)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn legacy_inbox_preserves_structured_titles_fields_and_timestamps(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Structured Inbox QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO incoming_letters(letter_code,institution_name,sender_name,sender_phone,meeting_topic,
        appointment_date,appointment_time,division_scope,target_user_id,target_name_snapshot,target_role_snapshot,submitted_at)
        VALUES ('QA-123','Roxwood QA','Sender','123','<Agenda>','2026-12-19','10:00','Executive',
        {user.id},'Target','Staff','2099-12-19 10:30:00')"#).statement().await?;
    app.get("/actions/get_inbox.php").acting_as(&user).await.assert_ok()
        .assert_json_path("items.0.title", "Surat Masuk: Roxwood QA")
        .assert_json_path("items.0.created_at", "2099-12-19 10:30:00")
        .assert_json_path("items.0.created_at_label", "19 Dec 2099 10:30 WIB")
        .assert_json_path("items.0.message", "<div><small>Kode</small><div>QA-123</div></div><div><small>Divisi</small><div>Executive</div></div><div><small>Tanggal temu</small><div>2026-12-19</div></div><div><small>Jam temu</small><div>10:00:00</div></div><div><small>Tujuan</small><div>Target</div></div><div><small>Jabatan</small><div>Staff</div></div><div><small>Instansi</small><div>Roxwood QA</div></div><div><small>Pengirim</small><div>Sender</div></div><div><small>Telepon</small><div>123</div></div><div><small>Agenda / Keperluan</small><div>&lt;Agenda&gt;</div></div><div><small>Catatan</small><div></div></div>");
    Ok(())
}
