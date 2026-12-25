use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn cooperation_input_exports_respect_unit_permissions_and_period(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Export Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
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
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let institution = db::query!("INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type,notes) VALUES ('roxwood','QA Export Institution','daily','[claim_scope:per_institution] [calculation_mode:manual] [bandage_qty:2]') RETURNING id")
        .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
    let other = db::query!("INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type) VALUES ('other','QA Other Institution','daily') RETURNING id")
        .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
    db::query!("INSERT INTO general_affair_cooperation_inputs (code,unit_code,cooperation_id,document_at,input_by_name,setting_snapshot,quota_snapshot,medicine_total,status) VALUES ('QA-EXPORT','roxwood',{institution},'2026-12-17 10:30','QA Export Manager','{{}}','1x',180,'review')")
        .statement().await?;
    let query = format!("?range=custom&from=2026-12-17&to=2026-12-17&cooperation_id={institution}");
    for path in [
        "/dashboard/cooperation-inputs/export",
        "/dashboard/general_affair_kerjasama_input_export.php",
    ] {
        app.get(&format!("{path}{query}")).acting_as(&manager).await.assert_ok();
        app.get(path).await.assert_redirect_to("/login");
        app.get(path).acting_as(&staff).await.assert_forbidden();
        app.get(&format!("{path}?cooperation_id={other}"))
            .acting_as(&manager)
            .await
            .assert_status(400);
    }
    app.get("/dashboard/cooperation-inputs?range=last7")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("can_export", true);
    app.get("/dashboard/cooperation-inputs?range=custom&from=2026-12-17&to=2026-12-17&cooperation_id=0")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("inputs.0.code", "QA-EXPORT");
    Ok(())
}

#[laravel::test]
async fn cooperation_inputs_snapshot_and_status_are_scoped(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let manager = create!(UserRh {
        full_name: "Cooperation QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Cooperation QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "other"
    })
    .await?;
    let actor = manager.id as i32;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={actor}")
        .statement()
        .await?;
    let staff = create!(UserRh {
        full_name: "Cooperation QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO packages (name,unit_code,bandage_qty,ifaks_qty,painkiller_qty,price) VALUES ('QA Bandage','roxwood',2,0,0,90),('QA IFAKS','roxwood',0,1,0,100),('QA Painkiller','roxwood',0,0,1,100)")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO general_affair_cooperations
      (unit_code,institution_name,period_type,notes,is_active)
      VALUES ('roxwood','QA Cooperation','daily','[calculation_mode:manual] [bandage_qty:2] [ifaks_qty:1] [painkiller_qty:1]',1)"#)
      .statement().await?;
    db::query!(
        r#"INSERT INTO general_affair_cooperations
      (unit_code,institution_name,period_type,notes,is_active)
      VALUES ('roxwood','QA Legacy','daily','legacy',1)"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO general_affair_cooperation_packages (cooperation_id,package_id)
      SELECT c.id,p.id FROM general_affair_cooperations c CROSS JOIN packages p
      WHERE c.institution_name='QA Legacy' AND p.unit_code='roxwood' AND p.name LIKE 'QA %'"#
    )
    .statement()
    .await?;
    let setting = db::query!("SELECT id FROM general_affair_cooperations WHERE institution_name='QA Cooperation'")
        .select_one()
        .await?
        .or_abort(500)?;
    let setting_id: i64 = setting.try_get("id")?;
    let setting_id = setting_id.to_string();
    let legacy_action = "/dashboard/general_affair_kerjasama_input_action.php";
    app.post(legacy_action)
        .acting_as(&manager)
        .attach("kta_file", Attachment::fake_image("kta.png", 32, 32))
        .form([
            ("action", "create_record"),
            ("cooperation_id", setting_id.as_str()),
            ("document_date", "2026-12-16"),
            ("document_time", "09:30"),
            ("notes", "QA legacy action"),
        ])
        .await
        .assert_redirect_to("/dashboard/cooperation-inputs");
    let legacy_id = db::query!("SELECT id FROM general_affair_cooperation_inputs WHERE notes='QA legacy action'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?
        .to_string();
    for status in ["review", "active", "archived"] {
        app.post(legacy_action)
            .acting_as(&manager)
            .form([
                ("action", "update_status"),
                ("record_id", legacy_id.as_str()),
                ("status", status),
            ])
            .await
            .assert_redirect_to("/dashboard/cooperation-inputs");
        app.assert_database_has(
            "general_affair_cooperation_inputs",
            json!({"notes":"QA legacy action","status":status}),
        )
        .await;
    }
    app.post(legacy_action)
        .acting_as(&staff)
        .form([
            ("action", "update_status"),
            ("record_id", legacy_id.as_str()),
            ("status", "paid"),
        ])
        .await
        .assert_forbidden();
    app.post(legacy_action)
        .acting_as(&staff)
        .form([("action", "delete_record"), ("record_id", legacy_id.as_str())])
        .await
        .assert_forbidden();
    app.post(legacy_action)
        .acting_as(&manager)
        .form([("action", "delete_record"), ("record_id", legacy_id.as_str())])
        .await
        .assert_redirect_to("/dashboard/cooperation-inputs");
    app.get("/dashboard/cooperation-inputs")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/cooperation-inputs")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CooperationInputs");
    app.get("/dashboard/cooperation-inputs")
        .acting_as(&staff)
        .await
        .assert_ok();
    app.post("/dashboard/cooperation-inputs")
        .acting_as(&manager)
        .attach("kta_file", Attachment::fake_image("kta.png", 32, 32))
        .form([
            ("cooperation_id", setting_id.as_str()),
            ("document_at", "2026-12-17T10:30"),
            ("notes", "QA"),
        ])
        .await
        .assert_redirect_to("/dashboard/cooperation-inputs");
    let row = db::query!("SELECT id FROM general_affair_cooperation_inputs WHERE notes='QA'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i64 = row.try_get("id")?;
    app.assert_database_has(
        "general_affair_cooperation_inputs",
        json!({"id":id,"medicine_total":290,"status":"pending"}),
    )
    .await;
    let shared = db::query!(
        r#"SELECT r.id,r.status,a.file_name FROM secretary_file_records r
        JOIN general_affair_cooperation_inputs i ON i.code=r.file_code
        JOIN secretary_file_record_attachments a ON a.record_id=r.id
        WHERE i.id={id} AND r.file_category='cooperation'"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let shared_id: i64 = shared.try_get("id")?;
    assert_eq!(shared.try_get::<String>("status")?, "draft");
    assert_eq!(shared.try_get::<String>("file_name")?, "KTA");
    db::query!("UPDATE secretary_file_records SET status='review',description='Shared update' WHERE id={shared_id}")
        .statement()
        .await?;
    let filtered =
        format!("/dashboard/cooperation-inputs?range=custom&from=2026-12-17&to=2026-12-17&cooperation_id={setting_id}");
    app.get(&filtered)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("inputs.0.status", "review")
        .equals("inputs.0.notes", "Shared update");
    app.post(&format!("/dashboard/cooperation-inputs/{id}/status"))
        .acting_as(&manager)
        .json(json!({"status":"review"}))
        .await
        .assert_status(422);
    db::query!("UPDATE secretary_file_records SET status='draft' WHERE id={shared_id}")
        .statement()
        .await?;
    let legacy = db::query!("SELECT id FROM general_affair_cooperations WHERE institution_name='QA Legacy'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?
        .to_string();
    app.post("/dashboard/cooperation-inputs")
        .acting_as(&manager)
        .attach("kta_file", Attachment::fake_image("kta.png", 32, 32))
        .form([
            ("cooperation_id", legacy.as_str()),
            ("document_at", "2026-12-17T10:30"),
            ("notes", "QA legacy"),
        ])
        .await
        .assert_redirect_to("/dashboard/cooperation-inputs");
    app.assert_database_has(
        "general_affair_cooperation_inputs",
        json!({"notes":"QA legacy","medicine_total":290}),
    )
    .await;
    let doc = format!("/dashboard/cooperation-inputs/{id}/document");
    app.get(&doc).acting_as(&manager).await.assert_ok();
    app.get(&doc).acting_as(&other).await.assert_status(404);
    let status = format!("/dashboard/cooperation-inputs/{id}/status");
    app.post(&status)
        .acting_as(&staff)
        .json(json!({"status":"paid"}))
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/cooperation-inputs/{id}/delete"))
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post(&status)
        .acting_as(&other)
        .json(json!({"status":"paid"}))
        .await
        .assert_status(422);
    app.post(&status)
        .acting_as(&manager)
        .json(json!({"status":"review"}))
        .await
        .assert_redirect();
    app.post(&status)
        .acting_as(&manager)
        .json(json!({"status":"paid"}))
        .await
        .assert_redirect();
    app.assert_database_has("general_affair_cooperation_inputs", json!({"id":id,"status":"paid"}))
        .await;
    app.assert_database_has(
        "secretary_file_records",
        json!({"id":shared_id,"status":"paid","paid_by":actor}),
    )
    .await;
    app.post(&format!("/dashboard/cooperation-inputs/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.get(&doc).acting_as(&manager).await.assert_status(404);
    let remaining = db::query!("SELECT id FROM secretary_file_records WHERE id={shared_id}")
        .select_one()
        .await?;
    assert!(remaining.is_none());
    Ok(())
}
