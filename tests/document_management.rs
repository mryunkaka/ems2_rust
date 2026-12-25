use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn document_management_scopes_uploads_and_folder_moves(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let executive = create!(UserRh {
        full_name: "Document QA Executive",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Document QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Lead Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={executive.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={staff.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medical Affair','QA Root'),('roxwood','Executive','QA Executive')").statement().await?;
    let root = db::query!("SELECT id FROM document_folders WHERE name='QA Root'")
        .select_one()
        .await?
        .or_abort(500)?;
    let root: i32 = root.try_get("id")?;
    app.get("/dashboard/document-management")
        .acting_as(&executive)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DocumentManagement");
    app.get(&format!("/dashboard/document_manage.php?browse_folder={root}"))
        .acting_as(&staff)
        .await
        .assert_redirect_to(&format!("/dashboard/document-management?browse_folder={root}"));
    app.get(&format!("/dashboard/dokumen.php?folder={root}"))
        .acting_as(&staff)
        .await
        .assert_redirect_to(&format!("/dashboard/documents?folder={root}"));
    app.get(&format!("/dashboard/document-management?browse_folder={root}"))
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("browse_folder", root);
    app.get("/dashboard/document-management?browse_folder=2147483647")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("browse_folder", serde_json::Value::Null);
    app.post("/dashboard/document-management/folders")
        .acting_as(&executive)
        .json(json!({"name":"QA Child","parent_id":root}))
        .await
        .assert_redirect();
    let child = db::query!("SELECT id FROM document_folders WHERE name='QA Child'")
        .select_one()
        .await?
        .or_abort(500)?;
    let child: i32 = child.try_get("id")?;
    app.post(&format!("/dashboard/document-management/folders/{root}/move"))
        .acting_as(&executive)
        .json(json!({"parent_id":child}))
        .await
        .assert_status(422);
    app.post("/dashboard/document-management")
        .acting_as(&staff)
        .attach(
            "document",
            Attachment::from_data(b"QA searchable text".to_vec(), "qa.txt").mime("text/plain"),
        )
        .form([
            ("folder_id", child.to_string().as_str()),
            ("title", "QA Upload"),
            ("tags", "qa"),
        ])
        .await
        .assert_redirect();
    let doc = db::query!("SELECT id FROM document_files WHERE title='QA Upload'")
        .select_one()
        .await?
        .or_abort(500)?;
    let doc: i32 = doc.try_get("id")?;
    app.get(&format!("/dashboard/document_manage.php?edit={doc}"))
        .acting_as(&staff)
        .await
        .assert_redirect_to(&format!("/dashboard/document-management?edit={doc}"));
    app.get(&format!("/dashboard/document-management?edit={doc}"))
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("edit", doc);
    app.get(&format!("/dashboard/documents/{doc}"))
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("detail.can_edit", true);
    app.post(&format!("/dashboard/document-management/{doc}/update"))
        .acting_as(&staff)
        .json(json!({"title":"QA Edited","tags":"qa","manual_content":"updated text"}))
        .await
        .assert_redirect();
    app.post(&format!("/dashboard/document-management/folders/{child}/delete"))
        .acting_as(&executive)
        .json(json!({}))
        .await
        .assert_status(422);
    app.post(&format!("/dashboard/document-management/{doc}/delete"))
        .acting_as(&staff)
        .await
        .assert_redirect();
    app.post(&format!("/dashboard/document-management/folders/{child}/move"))
        .acting_as(&executive)
        .json(json!({"parent_id":0,"division":"Executive"}))
        .await
        .assert_redirect();
    app.assert_database_has("document_folders", json!({"id":child,"division":"Executive"}))
        .await;
    app.post(&format!("/dashboard/document-management/folders/{child}/delete"))
        .acting_as(&executive)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn legacy_document_actions_enforce_roles_and_delete_subtrees(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let executive = create!(UserRh {
        full_name: "Document Legacy Executive",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh {
        full_name: "Document Legacy Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Lead Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Document Legacy Staff",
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
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager.id} OR id={staff.id}")
        .statement()
        .await?;
    let path = "/dashboard/document_manage_action.php";
    app.post(path)
        .acting_as(&staff)
        .json(json!({"action":"create_folder","name":"Denied","division":"Medical Affair"}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"create_folder","name":"Denied","division":"Medical Affair"}))
        .await
        .assert_forbidden();
    app.post(path).acting_as(&executive).json(json!({"action":"create_folder","name":"Legacy Root","division":"Medical Affair","description":"QA folder"})).await.assert_redirect();
    let root = db::query!("SELECT id FROM document_folders WHERE name='Legacy Root'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"create_folder","name":"Legacy Child","parent_id":root}))
        .await
        .assert_redirect();
    let child = db::query!("SELECT id FROM document_folders WHERE name='Legacy Child'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(path)
        .acting_as(&manager)
        .attach(
            "document",
            Attachment::from_data(b"QA searchable text".to_vec(), "qa.txt"),
        )
        .form([
            ("action", "upload"),
            ("folder_id", child.to_string().as_str()),
            ("title", "Legacy document"),
        ])
        .await
        .assert_redirect();
    let doc = db::query!("SELECT id FROM document_files WHERE title='Legacy document'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"edit_document","document_id":doc,"title":"Edited legacy","manual_content":"QA manual"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"move_document","document_id":doc,"target_folder_id":root}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"move_document","document_id":doc,"target_folder_id":root}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"rename_folder","folder_id":child,"name":"Renamed Child"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"move_folder","folder_id":child,"division":"Executive"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"move_folder","folder_id":child,"target_parent_id":root}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"delete_folder","folder_id":root}))
        .await
        .assert_status(422);
    app.assert_database_has("document_files", json!({"id":doc,"folder_id":root}))
        .await;
    app.post(path)
        .acting_as(&executive)
        .json(json!({"action":"delete_folder","folder_id":root,"force":1}))
        .await
        .assert_redirect();
    assert!(
        db::query!("SELECT id FROM document_folders WHERE id={root} OR id={child}")
            .select_one()
            .await?
            .is_none()
    );
    assert!(
        db::query!("SELECT id FROM document_files WHERE id={doc}")
            .select_one()
            .await?
            .is_none()
    );
    app.assert_database_has(
        "document_activity_logs",
        json!({"folder_id":root,"action":"folder_deleted"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn document_operations_follow_selected_unit_and_recheck_permissions(app: Application) -> laravel::Result<()> {
    let executive = create!(UserRh {
        full_name: "Document Session QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = executive.id as i64;
    db::query!("UPDATE user_rh SET division='Executive',can_view_all_units=1 WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO document_folders (unit_code,division,name) VALUES ('alta','Executive','Alta Executive Root')"
    )
    .statement()
    .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Document Session QA","pin":"1234"}))
        .await;
    let selected = app.get("/dashboard?unit=alta").with_cookies_from(&login).await;
    selected.assert_ok();
    app.post("/dashboard/document-management/folders")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"name":"Alta Session Folder","division":"Executive"}))
        .await
        .assert_redirect();
    let folder = db::query!("SELECT id FROM document_folders WHERE unit_code='alta' AND name='Alta Session Folder'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
    let document = db::query!(
        r#"INSERT INTO document_files
        (unit_code,folder_id,division,title,original_filename,file_path,extraction_status)
        VALUES ('alta',{folder},'Executive','Alta QA','qa.txt','documents/qa.txt','done') RETURNING id"#
    )
    .select_one()
    .await?
    .or_abort(500)?
    .try_get::<i32>("id")?;
    app.get("/dashboard/documents")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("folders.1.id", folder);
    app.get(&format!("/dashboard/documents/{document}"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok();
    app.post(&format!("/dashboard/document-management/{document}/update"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"title":"Alta QA Updated"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "document_activity_logs",
        json!({"unit_code":"alta","document_id":document,"action":"edited"}),
    )
    .await;
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/documents/{document}"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_status(404);
    app.post(&format!("/dashboard/document-management/{document}/delete"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_status(404);
    Ok(())
}
