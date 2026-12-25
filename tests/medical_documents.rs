use app::models::UserRh;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn medical_documents_allow_non_staff_roles(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Medical Documents Trainer QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/medical-documents")
        .acting_as(&user)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn legacy_medical_document_upload_preserves_old_documents_and_resets_verification(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let manager = create!(UserRh {
        full_name: "Legacy Documents Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Legacy Documents Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        dokumen_lainnya: "storage/user_docs/old.png"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET documents_verified_at=NOW(),documents_verified_by={manager.id},documents_verified_hash='qa' WHERE id={medic.id}")
        .statement().await?;
    let id = medic.id.to_string();
    app.post("/dashboard/input_dokumen_medis_action.php")
        .acting_as(&manager)
        .attach("academy_doc_file[]", Attachment::fake_image("academy.png", 32, 32))
        .form([("medic_user_id", id.as_str()), ("academy_doc_name[]", "Pelatihan")])
        .await
        .assert_redirect_to(&format!("/dashboard/medical-documents?medic_id={}", medic.id));
    let row = laravel::db::query!(
        "SELECT dokumen_lainnya,documents_verified_at,documents_verified_by FROM user_rh WHERE id={medic.id}"
    )
    .select_one()
    .await?
    .unwrap();
    let raw: String = row.try_get("dokumen_lainnya")?;
    let docs: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(docs[0]["path"], "storage/user_docs/old.png");
    assert_eq!(docs[1]["name"], "Pelatihan");
    assert!(docs[1]["id"].as_str().is_some());
    assert!(row.try_get::<Option<String>>("documents_verified_at")?.is_none());
    assert!(row.try_get::<Option<i32>>("documents_verified_by")?.is_none());
    app.get("/dashboard/medical-documents")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("suggestions.0", "Pelatihan");
    Ok(())
}

#[laravel::test]
async fn medical_document_upload_is_scoped_and_preserves_other_files(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let manager = create!(UserRh {
        full_name: "Documents Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Documents Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        dokumen_lainnya: "legacy text"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Documents Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = medic.id.to_string();
    let other_id = other.id.to_string();
    let other_documents = json!([{"name":"Dokumen Unit Lain","path":"qa/other.png"}]).to_string();
    laravel::db::query!("UPDATE user_rh SET dokumen_lainnya={other_documents} WHERE id={other.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-documents")
        .acting_as(&medic)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/medical-documents")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalDocuments")
        .equals("suggestions", json!([]));
    app.post("/dashboard/medical-documents")
        .acting_as(&manager)
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .form([("medic", other_id.as_str())])
        .await
        .assert_status(404);
    app.post("/dashboard/medical-documents")
        .acting_as(&manager)
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .form([("medic", id.as_str())])
        .await
        .assert_redirect_to(&format!("/dashboard/medical-documents?medic_id={}", medic.id));
    let row = laravel::db::query!("SELECT file_ktp, dokumen_lainnya FROM user_rh WHERE id = {medic.id}")
        .select_one()
        .await?
        .unwrap();
    let path: String = row.try_get("file_ktp")?;
    let legacy: String = row.try_get("dokumen_lainnya")?;
    assert!(path.starts_with("managed-medical-documents/"));
    assert_eq!(legacy, "legacy text");
    Ok(())
}
