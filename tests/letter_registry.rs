use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn letter_registry_accepts_valid_divisions_in_both_units(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Letter Division Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = staff.id as i32;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={id}::bigint")
        .statement()
        .await?;
    app.get("/dashboard/letter-registry")
        .acting_as(&staff)
        .await
        .assert_ok();
    db::query!("UPDATE user_rh SET division='Unknown Division' WHERE id={id}::bigint")
        .statement()
        .await?;
    app.get("/dashboard/letter-registry")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn letters_link_revise_and_protect_records(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Letters QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Letters QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={manager.id}")
        .statement()
        .await?;
    app.get("/dashboard/letter-registry")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.get("/dashboard/letter-monitoring")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LetterRegistry");
    let incoming = json!({"kind":"incoming","code":"QA-IN-001","institution":"QA Hospital","contact":"QA Sender","phone":"1234","title":"QA Meeting","body":"Agenda","decisions":"","follow_up":"","participants":"","date":"2026-12-17","time":"10:00","scope":"Secretary","target":manager.id,"incoming":null,"outgoing":null});
    app.post("/dashboard/letter-registry")
        .acting_as(&manager)
        .json(incoming)
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM incoming_letters WHERE letter_code='QA-IN-001'")
        .select_one()
        .await?
        .unwrap();
    let id: i64 = row.try_get("id")?;
    let outgoing = json!({"kind":"outgoing","code":"QA-OUT-001","institution":"QA Hospital","contact":"QA Recipient","phone":"1234","title":"QA Reply","body":"Reply body","decisions":"","follow_up":"","participants":"","date":"2026-12-17","time":"11:00","scope":"Secretary","target":null,"incoming":id,"outgoing":null});
    app.post("/dashboard/letter-registry")
        .acting_as(&manager)
        .json(outgoing)
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM outgoing_letters WHERE outgoing_code='QA-OUT-001'")
        .select_one()
        .await?
        .unwrap();
    let outgoing_id: i64 = row.try_get("id")?;
    let edit = json!({"kind":"outgoing","code":"QA-OUT-001","institution":"QA Hospital",
        "title":"QA Revised","body":"Updated reply","scope":"Secretary","incoming":id});
    for _ in 0..2 {
        app.post(&format!("/dashboard/letter-registry/{outgoing_id}/update"))
            .acting_as(&manager)
            .json(edit.clone())
            .await
            .assert_redirect();
    }
    app.assert_database_has(
        "outgoing_letters",
        json!({"id":outgoing_id,"revision_count":2,"revision_label":"revisi-02"}),
    )
    .await;
    app.post(&format!("/dashboard/letter-registry/{id}/read"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.assert_database_has("incoming_letters", json!({"id":id,"status":"read"}))
        .await;
    app.post(&format!("/dashboard/letter-registry/incoming/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.assert_database_has(
        "outgoing_letters",
        json!({"outgoing_code":"QA-OUT-001","incoming_letter_id":null}),
    )
    .await;
    app.get("/dashboard/letter-registry")
        .acting_as(&manager)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn letter_codes_preview_and_save_follow_monthly_sequence(app: Application) -> laravel::Result<()> {
    let secretary = create!(UserRh {
        full_name: "Letter Code QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={secretary.id}")
        .statement()
        .await?;
    let preview = "/dashboard/letter-code?kind=minutes&date=2026-04-28&institution=Roxwood%20Hospital";
    app.get(preview).await.assert_redirect_to("/login");
    app.get(preview)
        .acting_as(&secretary)
        .await
        .assert_json(json!({"code":"001/NOT-SR/RH/IV/2026"}));
    app.get("/dashboard/letter-code?kind=incoming")
        .acting_as(&secretary)
        .await
        .assert_invalid(&["institution"]);
    let minutes = json!({"kind":"minutes","code":"007/NOT-RH/RH/IV/2026",
        "title":"QA Minutes","body":"Summary","participants":"Secretary","date":"2026-04-28",
        "time":"10:00","scope":"Secretary"});
    app.post("/dashboard/letter-registry")
        .acting_as(&secretary)
        .json(minutes.clone())
        .await
        .assert_redirect();
    app.get(preview)
        .acting_as(&secretary)
        .await
        .assert_json(json!({"code":"008/NOT-SR/RH/IV/2026"}));
    app.post("/dashboard/letter-registry")
        .acting_as(&secretary)
        .json(minutes)
        .await
        .assert_status(422);
    let auto = json!({"kind":"minutes","title":"QA Automatic","body":"Summary",
        "participants":"Secretary","date":"2026-04-28","time":"10:00","scope":"Secretary"});
    app.post("/dashboard/letter-registry")
        .acting_as(&secretary)
        .json(auto)
        .await
        .assert_redirect();
    app.assert_database_has("meeting_minutes", json!({"minutes_code":"008/NOT-SR/RH/IV/2026"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_letter_code_preview_validates_categories_and_linked_institutions(
    app: Application,
) -> laravel::Result<()> {
    let secretary = create!(UserRh {
        full_name: "Legacy Letter QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={secretary.id}")
        .statement()
        .await?;
    let endpoint = "/ajax/generate_surat_code.php";
    app.get(&format!("{endpoint}?type=minutes&date=2024-04-28"))
        .await
        .assert_redirect_to("/login");
    app.get(&format!("{endpoint}?type=minutes"))
        .acting_as(&secretary)
        .await
        .assert_status(422);
    app.get(&format!(
        "{endpoint}?type=secretary_file&date=2024-04-28&counterparty_name=Roxwood%20Hospital&file_category=contract"
    ))
    .acting_as(&secretary)
    .await
    .assert_json(json!({"success":true,"code":"001/KTR-RH/RH/IV/2024"}));
    app.post(endpoint)
        .acting_as(&secretary)
        .json(json!({"type":"confidential","date":"2024-04-28","counterparty_name":"City Hospital","letter_direction":"outgoing"}))
        .await
        .assert_json(json!({"success":true,"code":"001/SKR-CH/RH/IV/2024"}));
    let incoming = json!({"kind":"incoming","code":"QA-LINK-IN","institution":"City Hospital",
        "contact":"Sender","title":"Meeting","date":"2024-04-28","time":"10:00",
        "scope":"Secretary","target":secretary.id});
    app.post("/dashboard/letter-registry")
        .acting_as(&secretary)
        .json(incoming)
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM incoming_letters WHERE letter_code='QA-LINK-IN'")
        .select_one()
        .await?
        .unwrap();
    let id: i64 = row.try_get("id")?;
    app.get(&format!(
        "{endpoint}?type=minutes&date=2024-04-28&incoming_letter_id={id}"
    ))
    .acting_as(&secretary)
    .await
    .assert_json(json!({"success":true,"code":"001/NOT-CH/RH/IV/2024"}));
    app.get(&format!(
        "/dashboard/letter-code?kind=minutes&date=2024-04-28&institution=Wrong&incoming={id}"
    ))
    .acting_as(&secretary)
    .await
    .assert_json(json!({"code":"001/NOT-CH/RH/IV/2024"}));
    Ok(())
}

#[laravel::test]
async fn legacy_letter_actions_preserve_links_revisions_and_attachments(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let manager = create!(UserRh {
        full_name: "Legacy Letter Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let secretary = create!(UserRh {
        full_name: "Legacy Letter Secretary",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Secretary' WHERE id={manager.id} OR id={secretary.id}")
        .statement()
        .await?;
    let path = "/dashboard/surat_menyurat_action.php";
    app.post("/dashboard/letter-registry")
        .acting_as(&manager)
        .json(json!({
            "kind":"incoming","code":"QA-LEG-IN","institution":"QA Hospital","title":"QA meeting",
            "date":"2026-12-19","time":"09:00","scope":"Secretary","target":secretary.id
        }))
        .await
        .assert_redirect();
    let incoming = db::query!("SELECT id FROM incoming_letters WHERE letter_code='QA-LEG-IN'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&secretary)
        .json(json!({"action":"mark_incoming_read","letter_id":incoming}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&secretary)
        .attach(
            "attachments[]",
            laravel::http::client::Attachment::from_data(b"QA letter".to_vec(), "qa.txt"),
        )
        .form([
            ("action", "add_outgoing_letter"),
            ("outgoing_code", "QA-LEG-OUT"),
            ("institution_name", "QA Hospital"),
            ("subject", "QA reply"),
            ("letter_body", "QA body"),
            ("division_scope", "Secretary"),
            ("incoming_letter_id", incoming.to_string().as_str()),
        ])
        .await
        .assert_redirect();
    let outgoing = db::query!("SELECT id FROM outgoing_letters WHERE outgoing_code='QA-LEG-OUT'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&secretary)
        .json(json!({"action":"edit_outgoing_letter","letter_id":outgoing,
        "outgoing_code":"QA-LEG-OUT","institution_name":"QA Hospital","subject":"Revised","letter_body":"Updated",
        "division_scope":"Secretary","incoming_letter_id":incoming}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .attach(
            "attachments[]",
            laravel::http::client::Attachment::from_data(b"QA minutes".to_vec(), "minutes.txt"),
        )
        .form([
            ("action", "add_meeting_minutes"),
            ("minutes_code", "QA-LEG-MIN"),
            ("meeting_title", "QA meeting"),
            ("meeting_date", "2026-12-19"),
            ("meeting_time", "10:00"),
            ("participants", "QA team"),
            ("summary", "QA summary"),
            ("division_scope", "Secretary"),
            ("outgoing_letter_id", outgoing.to_string().as_str()),
        ])
        .await
        .assert_redirect();
    let minutes = db::query!("SELECT id FROM meeting_minutes WHERE minutes_code='QA-LEG-MIN'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post(path).acting_as(&secretary).json(json!({"action":"edit_meeting_minutes","minutes_id":minutes,
        "minutes_code":"QA-LEG-MIN","meeting_title":"Updated meeting","meeting_date":"2026-12-19",
        "meeting_time":"10:30","participants":"QA team","summary":"Updated","division_scope":"Secretary","outgoing_letter_id":outgoing}))
        .await.assert_redirect();
    app.post(path)
        .acting_as(&secretary)
        .json(json!({"action":"delete_meeting_minutes","minutes_id":minutes}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_incoming_letter","letter_id":incoming}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_outgoing_letter","letter_id":outgoing}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_meeting_minutes","minutes_id":minutes}))
        .await
        .assert_redirect();
    assert!(
        db::query!("SELECT id FROM meeting_minutes WHERE id={minutes}")
            .select_one()
            .await?
            .is_none()
    );
    assert!(
        db::query!("SELECT id FROM outgoing_letter_attachments WHERE outgoing_letter_id={outgoing}")
            .select_one()
            .await?
            .is_none()
    );
    Ok(())
}
