use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn disciplinary_monitor_only_shows_own_records(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Disciplinary QA User",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Disciplinary QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let id = user.id as i32;
    let other_id = other.id as i32;
    db::query!(
        r#"INSERT INTO disciplinary_cases
        (case_code, subject_user_id, case_name, case_date, total_points, created_by)
        VALUES ('QA-OWN', {id}, 'Own case', CURRENT_DATE, 20, {id}),
               ('QA-OTHER', {other_id}, 'Other case', CURRENT_DATE, 50, {id})"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO disciplinary_point_reductions
        (subject_user_id, reduction_type, reduction_points, activity_date, created_by)
        VALUES ({id}, 'dpjp_minor', 8, CURRENT_DATE, {id}),
               ({other_id}, 'dpjp_minor', 10, CURRENT_DATE, {id})"#
    )
    .statement()
    .await?;
    app.get("/dashboard/disciplinary-monitor")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DisciplinaryMonitor")
        .equals("total_points", 20)
        .equals("reduced_points", 8)
        .equals("active_points", 12)
        .equals("recommendation", "Pembinaan")
        .equals("cases.0.code", "QA-OWN");
    Ok(())
}

#[laravel::test]
async fn disciplinary_monitor_attachments_are_private_to_the_subject(app: Application) -> laravel::Result<()> {
    let disk = laravel::storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Monitor Attachment Owner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Monitor Attachment Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let owner_id = owner.id as i32;
    let case = db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,created_by) VALUES ('MONITOR-FILE-QA',{owner_id},'QA',CURRENT_DATE,{owner_id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let file = db::query!("INSERT INTO disciplinary_case_attachments (case_id,file_name,file_path) VALUES ({case},'qa.txt','disciplinary-cases/qa.txt') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    disk.put("disciplinary-cases/qa.txt", b"QA".as_slice()).await?;
    let url = format!("/dashboard/disciplinary-monitor/attachments/case/{file}");
    app.get(&url).await.assert_redirect_to("/login");
    app.get(&url).acting_as(&other).await.assert_not_found();
    app.get(&url).acting_as(&owner).await.assert_ok();
    disk.put("disciplinary-cases/qa.png", b"synthetic image".as_slice())
        .await?;
    let image = db::query!("INSERT INTO disciplinary_case_attachments (case_id,file_name,file_path) VALUES ({case},'qa.png','disciplinary-cases/qa.png') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let preview = format!("/dashboard/disciplinary-preview/case/{image}");
    app.get(&preview).await.assert_redirect_to("/login");
    app.get(&preview).acting_as(&other).await.assert_not_found();
    app.get(&preview)
        .acting_as(&owner)
        .await
        .assert_json_path("type", "image");
    app.get(&format!("{preview}/file"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.get(&format!("{preview}/file")).acting_as(&owner).await.assert_ok();
    app.get(&format!("/dashboard/disciplinary-preview/case/{file}"))
        .acting_as(&owner)
        .await
        .assert_status(415);
    let legacy = "/ajax/disciplinary_file_preview.php?path=disciplinary-cases%2Fqa.png";
    app.get(legacy)
        .acting_as(&owner)
        .await
        .assert_json_path("type", "image");
    app.get(legacy)
        .acting_as(&other)
        .await
        .assert_forbidden()
        .assert_json_path("success", false)
        .assert_json_path("message", "Akses file tidak diizinkan.");
    app.get("/ajax/disciplinary_file_preview.php")
        .acting_as(&owner)
        .await
        .assert_status(400)
        .assert_json_path("message", "Path file tidak valid.");
    app.get("/ajax/disciplinary_file_preview.php?path=disciplinary-cases%2Fmissing.png")
        .acting_as(&owner)
        .await
        .assert_not_found()
        .assert_json_path("message", "File tidak ditemukan.");
    app.get("/ajax/disciplinary_file_preview.php?path=%2Fdisciplinary-cases%2Fqa.png")
        .acting_as(&owner)
        .await
        .assert_json_path("type", "image");
    app.get("/ajax/disciplinary_file_preview.php?path=disciplinary-cases%2Fqa.txt")
        .acting_as(&owner)
        .await
        .assert_status(415)
        .assert_json_path("message", "Tipe file tidak didukung untuk preview.");
    app.get("/dashboard/disciplinary-monitor")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("cases.0.attachments.0.available", true);
    Ok(())
}
