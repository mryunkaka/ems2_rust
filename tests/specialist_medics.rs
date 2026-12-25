use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn specialist_document_previews_require_unit_access_and_resolve_owned_recoveries(
    app: Application,
) -> laravel::Result<()> {
    use laravel::storage;
    use sha2::{Digest, Sha256};

    let _disk = storage::fake("local")?;
    let viewer = create!(UserRh {
        full_name: "Specialist Document Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let owner = create!(UserRh {
        full_name: "Specialist Document Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={viewer.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET citizen_id='QA-DOC-ID',position='paramedic',file_ktp='storage/user_docs/old.png' WHERE id={owner.id}")
        .statement()
        .await?;
    let original = "storage/user_docs/old.png";
    let recovered = "user-documents/recovered/specialist-qa.png";
    let hash = Sha256::digest(original.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let refs =
        serde_json::json!([{"label":"KTP","path":original},{"label":"Missing","path":"../secret.png"}]).to_string();
    db::query!("INSERT INTO specialist_medic_snapshots(unit_code,source_row,full_name,citizen_id,position,status,document_references) VALUES ('roxwood',1,'Specialist Document Owner','QA-DOC-ID','paramedic','Available',{refs}::jsonb),('alta',2,'Other','OTHER','paramedic','Available',{refs}::jsonb)")
        .statement().await?;
    db::query!("INSERT INTO user_document_recoveries(user_id,reference_hash,file_path,reason,restored_by) VALUES ({owner.id},{hash},{recovered},'QA',{viewer.id})")
        .statement().await?;
    storage::put(recovered, "QA").await?;
    let identity = serde_json::json!(["Specialist Document Owner", "QA-DOC-ID", "KTP", original]).to_string();
    let key = Sha256::digest(identity.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let endpoint = format!("/dashboard/specialist-medics/documents/1/0?unit=roxwood&key={key}");
    app.get(&endpoint).await.assert_redirect_to("/login");
    app.get(&endpoint)
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_json_path("type", "image")
        .assert_json_path("title", "KTP");
    app.get(&format!(
        "/dashboard/specialist-medics/documents/1/0/file?unit=roxwood&key={key}"
    ))
    .acting_as(&viewer)
    .await
    .assert_ok();
    app.get(&format!(
        "/dashboard/specialist-medics/documents/1/1?unit=roxwood&key={key}"
    ))
    .acting_as(&viewer)
    .await
    .assert_not_found();
    app.get(&format!(
        "/dashboard/specialist-medics/documents/2/0?unit=alta&key={key}"
    ))
    .acting_as(&viewer)
    .await
    .assert_not_found();
    app.get("/dashboard/specialist-medics/documents/1/0?unit=roxwood&key=stale")
        .acting_as(&viewer)
        .await
        .assert_not_found();
    let local = format!(
        "/dashboard/specialist-medics/documents/{}/0?unit=roxwood&view=local&key={key}",
        owner.id
    );
    app.get(&local)
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_json_path("title", "KTP")
        .assert_json_path("type", "image");
    app.get(&format!(
        "/dashboard/specialist-medics/documents/{}/0/file?unit=roxwood&view=local&key={key}",
        owner.id
    ))
    .acting_as(&viewer)
    .await
    .assert_ok();
    Ok(())
}

#[laravel::test]
async fn legacy_specialist_export_uses_local_promotion_and_document_rules(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Specialist Export",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let docs = r#"[{"name":"KTP","path":"storage/qa.png"},{"name":"Course","path":"storage/course.png"}]"#;
    db::query!("UPDATE user_rh SET division='Medical Affair',position='specialist',specialist_degrees='Sp. B',tanggal_masuk='2020-01-01',tanggal_naik_dokter_spesialis='2025-04-03',dokumen_lainnya={docs} WHERE id={user.id}")
        .statement().await?;
    app.get("/dashboard/specialist-medics?view=local").acting_as(&user).await.assert_ok()
        .assert_inertia().equals("medics.0.joined","2025-04-03")
        .equals("medics.0.requirements","Belum Lengkap: KTP, KTA, SKB, Class Paramedic, Class Co. Asst, Operasi Kecil, Operasi Besar, Operasi Plastik, Sertifikat Visum");
    app.get("/dashboard/specialist-medics?view=local&position=specialist&search=QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("position", "specialist")
        .equals("search", "QA");
    app.get("/dashboard/specialist_medics_export.php?position=specialist")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "specialist_medis_specialist_");
    app.get("/dashboard/specialist_medics_export.php?position=")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "specialist_medis_semua_");
    Ok(())
}

#[laravel::test]
async fn specialist_medics_requires_login_and_scopes_to_unit(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Specialist QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let _other = create!(UserRh {
        full_name: "Other QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other-unit"
    })
    .await?;
    let medic_id = medic.id as i64;
    db::query!("UPDATE user_rh SET position = 'specialist', specialist_degrees = 'Sp. B', division = 'Medical Affair' WHERE id = {medic_id}")
        .statement()
        .await?;
    app.get("/dashboard/specialist-medics")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/specialist-medics?view=local")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistMedics")
        .equals("medics.0.name", "Specialist QA Medic");
    Ok(())
}

#[laravel::test]
async fn specialist_source_snapshot_is_read_only_and_scoped_to_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Snapshot QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("INSERT INTO specialist_medic_snapshots (unit_code,source_row,full_name,position,status,documents) VALUES ('qa-unit',1,'Source Medic','paramedic','Available','KTP SKB'),('other-unit',1,'Other Source Medic','trainee','Available','')")
        .statement().await?;
    app.get("/dashboard/specialist-medics")
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/specialist-medics/export?view=source")
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let id = user.id as i64;
    db::query!("UPDATE user_rh SET division = 'Medical Affair' WHERE id={id}")
        .statement()
        .await?;
    app.get("/dashboard/specialist-medics/export?view=source")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/specialist-medics/export?view=source&position=paramedic")
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/dashboard/specialist-medics/export?view=local")
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/dashboard/specialist-medics?view=source")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistMedics")
        .equals("source", true)
        .equals("source_count", 1)
        .equals("medics.0.name", "Source Medic");
    app.get("/dashboard/specialist-medics")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source", true)
        .equals("medics.0.name", "Source Medic");
    app.get("/dashboard/specialist-medics?view=local")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source", false);
    Ok(())
}

#[laravel::test]
async fn specialist_unit_selection_requires_account_permission(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Unit QA Reader",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair',position='paramedic' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO specialist_medic_snapshots (unit_code,source_row,full_name,position,status,documents) VALUES ('roxwood',1,'Roxwood QA','paramedic','Available',''),('alta',1,'Alta QA','paramedic','Available','')")
        .statement().await?;
    app.get("/dashboard/specialist-medics?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false)
        .equals("medics.0.name", "Roxwood QA");
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard/specialist-medics?unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true)
        .equals("medics.0.name", "Alta QA");
    app.get("/dashboard/specialist-medics/export?unit=alta&view=source")
        .acting_as(&user)
        .await
        .assert_ok();
    Ok(())
}
