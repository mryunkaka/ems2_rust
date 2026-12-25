use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn anniversary_images_require_a_greeting_in_the_viewers_unit(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "QA Anniversary Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Other Unit",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = owner.id as i32;
    db::query!("INSERT INTO work_anniversary_greetings (user_id,anniversary_year,greeting) VALUES ({id},2026,'QA')")
        .statement()
        .await?;
    let path = format!("storage/work_anniversary/{id}_2026.png");
    disk.put(&path, b"synthetic".as_slice()).await?;
    let url = format!("/ajax/secure_file.php?path={path}");
    app.get(&url).acting_as(&owner).await.assert_ok();
    app.get(&url).acting_as(&other).await.assert_forbidden();
    app.get(&format!(
        "/ajax/secure_file.php?path=storage/work_anniversary/{id}_2025.png"
    ))
    .acting_as(&owner)
    .await
    .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn secure_files_validate_paths_and_document_ownership(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Secure File Owner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Secure File Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET file_ktp='storage/user_docs/qa.png',division='Secretary' WHERE id={owner.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={other.id}")
        .statement()
        .await?;
    disk.put("storage/user_docs/qa.png", b"synthetic".as_slice()).await?;
    disk.put("storage/identity/qa.png", b"synthetic".as_slice()).await?;
    let url = "/ajax/secure_file.php?path=storage%2Fuser_docs%2Fqa.png";
    app.get(url).await.assert_redirect_to("/login");
    app.get(url).acting_as(&owner).await.assert_ok();
    app.get(url).acting_as(&other).await.assert_forbidden();
    app.get("/ajax/secure_file.php?path=storage%2Fidentity%2Fqa.png")
        .acting_as(&other)
        .await
        .assert_ok();
    app.get("/ajax/secure_file.php?path=storage%2Fidentity%2F..%2Fuser_docs%2Fqa.png")
        .acting_as(&owner)
        .await
        .assert_forbidden();
    app.get("/ajax/secure_file.php?path=storage%2Funknown%2Fqa.png")
        .acting_as(&owner)
        .await
        .assert_forbidden();
    app.get("/ajax/secure_file.php?path=storage%2Fidentity%2Fmissing.png")
        .acting_as(&owner)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn secure_files_protect_disciplinary_and_forensic_records(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Secure Record Owner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Secure Record Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let owner_id = owner.id as i32;
    let case = db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,created_by) VALUES ('SECURE-QA',{owner_id},'QA',CURRENT_DATE,{owner_id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    db::query!("INSERT INTO disciplinary_case_attachments (case_id,file_name,file_path) VALUES ({case},'qa.png','storage/disciplinary/cases/qa.png')")
        .statement().await?;
    db::query!("INSERT INTO medical_records (patient_name,medical_result_html,operasi_type,visibility_scope,created_by,ktp_file_path) VALUES ('QA','QA','minor','forensic_private',{owner_id},'storage/medical_records/private.png')")
        .statement().await?;
    disk.put("storage/disciplinary/cases/qa.png", b"synthetic".as_slice())
        .await?;
    disk.put("storage/medical_records/private.png", b"synthetic".as_slice())
        .await?;
    let url = "/ajax/secure_file.php?path=storage%2Fdisciplinary%2Fcases%2Fqa.png";
    app.get(url).acting_as(&owner).await.assert_ok();
    app.get(url).acting_as(&other).await.assert_forbidden();
    let private = "/ajax/secure_file.php?path=storage%2Fmedical_records%2Fprivate.png";
    app.get(private).acting_as(&owner).await.assert_forbidden();
    app.get(private).acting_as(&other).await.assert_forbidden();
    Ok(())
}
