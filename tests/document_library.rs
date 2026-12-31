use app::models::UserRh;
use laravel::db;
mod support;

#[laravel::test]
async fn document_search_uses_source_index_statistics_for_ranking(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Document Ranking QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medis','Rank QA')")
        .statement()
        .await?;
    let folder = db::query!("SELECT id FROM document_folders WHERE name='Rank QA'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
    db::query!(
        r#"INSERT INTO document_files
      (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status)
      VALUES ('roxwood',{folder},'Medis','Rank A','a.txt','documents/a.txt',
              repeat('luka ',140)||repeat('bakar ',7),'done'),
             ('roxwood',{folder},'Medis','Rank B','b.txt','documents/b.txt',
              repeat('luka ',90)||repeat('bakar ',21),'done')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO document_files
      (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status)
      SELECT 'roxwood',{folder},'Medis','Other '||n,'other.txt','documents/other.txt',
        (CASE WHEN n<=26 THEN 'luka ' ELSE '' END)||'penghubung '||
        (CASE WHEN n<=12 THEN 'bakar' ELSE '' END),'done' FROM generate_series(3,65) n"#
    )
    .statement()
    .await?;
    db::query!("INSERT INTO document_search_statistics(id,source_estimated_rows,source_rows) VALUES (1,56,65)")
        .statement()
        .await?;
    let response = app
        .get("/ajax/document_search.php?q=luka%20bakar")
        .acting_as(&user)
        .await;
    response.assert_ok();
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(body["items"][0]["title"], "Rank B");
    assert_eq!(body["items"][1]["title"], "Rank A");
    Ok(())
}

#[laravel::test]
async fn document_search_ignores_short_mysql_fulltext_tokens(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Document Search QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medis','Search QA')")
        .statement()
        .await?;
    let folder = db::query!("SELECT id FROM document_folders WHERE name='Search QA'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
    db::query!(
        r#"INSERT INTO document_files
      (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status)
      VALUES ('roxwood',{folder},'Medis','8. LUKA BAKAR','a.txt','documents/a.txt','Luka bakar','done'),
             ('roxwood',{folder},'Medis','Panduan','b.txt','documents/b.txt','Luka bakar ringan','done')"#
    )
    .statement()
    .await?;
    let response = app
        .get("/ajax/document_search.php?q=8.%20LUKA%20BAKAR")
        .acting_as(&user)
        .await;
    response.assert_ok();
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    let items = body["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["title"] == "8. LUKA BAKAR"));
    assert!(items.iter().any(|item| item["title"] == "Panduan"));
    Ok(())
}

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn document_library_searches_text_and_scopes_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    disk.put("storage/documents/qa.txt", b"QA content".as_slice()).await?;
    let manager = create!(UserRh {
        full_name: "Library QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={manager.id}")
        .statement()
        .await?;
    let other = create!(UserRh {
        full_name: "Library QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "other"
    })
    .await?;
    db::query!(
        r#"INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medical Affair','QA Folder')"#
    )
    .statement()
    .await?;
    let folder = db::query!("SELECT id FROM document_folders WHERE name='QA Folder'")
        .select_one()
        .await?
        .or_abort(500)?;
    let folder: i32 = folder.try_get("id")?;
    db::query!(r#"INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status)
      VALUES ('roxwood',{folder},'Medical Affair','QA Document','qa.txt','storage/documents/qa.txt','Unique search phrase','done')"#).statement().await?;
    let row = db::query!("SELECT id FROM document_files WHERE title='QA Document'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    db::query!(
        r#"INSERT INTO document_folders (unit_code,division,name)
      VALUES ('roxwood','Medical Affair','QA Parent')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"UPDATE document_folders SET parent_id=(SELECT id FROM document_folders WHERE name='QA Parent')
      WHERE id={folder}"#
    )
    .statement()
    .await?;
    db::query!(
        r#"UPDATE document_files SET uploaded_by_name_snapshot='QA Uploader',
      created_at='2026-12-21 09:30:00',file_ext='txt',file_size_bytes=2048,tags='QA tag'
      WHERE id={id}"#
    )
    .statement()
    .await?;
    app.get("/dashboard/documents?q=Unique%20search")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DocumentLibrary");
    app.get("/dashboard/documents")
        .acting_as(&manager)
        .await
        .assert_inertia()
        .component("DocumentLibrary")
        .has_count("files", 1)
        .equals("files.0.title", "QA Document")
        .equals("files.0.folder", folder);
    app.get(&format!("/dashboard/documents?folder={folder}"))
        .acting_as(&manager)
        .await
        .assert_ok();
    app.get(&format!("/dashboard/documents/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DocumentDetail")
        .equals("detail.breadcrumb", "QA Parent / QA Folder")
        .equals("detail.uploader", "QA Uploader")
        .equals("detail.created", "21 Dec 2026 09:30")
        .equals("detail.extension", "txt")
        .equals("detail.size_bytes", 2048)
        .equals("detail.tags", "QA tag");
    app.get(&format!("/dashboard/documents/{id}/file"))
        .acting_as(&manager)
        .await
        .assert_ok();
    app.get(&format!("/dashboard/documents/{id}"))
        .acting_as(&other)
        .await
        .assert_status(404);
    app.get(&format!("/dashboard/documents/{id}/file"))
        .acting_as(&other)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn document_search_ajax_ranks_phrases_across_divisions_within_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Document Search QA",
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
    let row = db::query!(
        "INSERT INTO document_folders (unit_code,division,name)
        VALUES ('roxwood','Medis','Parent QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let parent: i32 = row.try_get("id")?;
    let row = db::query!(
        "INSERT INTO document_folders (unit_code,division,name,parent_id)
        VALUES ('roxwood','Medis','Child QA',{parent}) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let child: i32 = row.try_get("id")?;
    db::query!("INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,file_ext,extracted_text,extraction_status)
        VALUES ('roxwood',{child},'Medis','Phrase QA','qa.txt','documents/qa.txt','txt','Unique & <tag> search phrase','done'),
        ('roxwood',{child},'Executive','Hidden QA','hidden.txt','documents/hidden.txt','txt','Unique search phrase','done'),
        ('roxwood',{child},'Medis','Pending QA','pending.txt','documents/pending.txt','txt','Unique search phrase','pending')")
        .statement().await?;
    app.get("/ajax/document_search.php?q=Unique%20search")
        .await
        .assert_redirect_to("/login");
    let response = app
        .get("/ajax/document_search.php?q=search%20phrase")
        .acting_as(&user)
        .await;
    response.assert_ok();
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    let items = body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let phrase = items.iter().find(|item| item["title"] == "Phrase QA").unwrap();
    assert_eq!(phrase["breadcrumb"], "Parent QA / Child QA");
    assert_eq!(phrase["ext"], "txt");
    assert!(
        phrase["snippet"]
            .as_str()
            .unwrap()
            .contains("&lt;tag&gt; <mark>search phrase</mark>")
    );
    let response = app
        .get("/ajax/document_search.php?q=Uniq%20sear")
        .acting_as(&user)
        .await;
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    assert!(
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["title"] == "Hidden QA")
    );
    app.get("/dashboard/documents?q=Uniq%20sear")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DocumentLibrary")
        .satisfies("docs", |docs: Vec<serde_json::Value>| {
            docs.iter().any(|d| d["title"] == "Phrase QA")
        });
    let cross = db::query!("SELECT id FROM document_files WHERE title='Hidden QA'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.get(&format!("/dashboard/documents/{cross}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("detail.folder", child)
        .equals("detail.can_edit", false);
    app.post(&format!("/dashboard/document-management/{cross}/delete"))
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.get("/ajax/document_search.php?q=x")
        .acting_as(&user)
        .await
        .assert_json_path_where("items", |items: Vec<serde_json::Value>| items.is_empty());
    Ok(())
}
