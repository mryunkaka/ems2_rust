use app::models::UserRh;
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn account_documents_only_link_available_files_and_use_owned_recoveries(app: Application) -> laravel::Result<()> {
    use laravel::{db, storage};
    use sha2::{Digest, Sha256};

    let _disk = storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Document Availability QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Document QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let original = "storage/user_docs/old.png";
    let recovered = "user-documents/recovered/qa.png";
    let academy = "storage/user_docs/academy-old.png";
    let hash = Sha256::digest(original.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let docs = json!([{"id":"qa-doc","name":"QA","path":academy}]).to_string();
    db::query!("UPDATE user_rh SET file_ktp={original},file_skb='storage/user_docs/missing.png',dokumen_lainnya={docs} WHERE id={owner.id}")
        .statement().await?;
    db::query!("INSERT INTO user_document_recoveries (user_id,reference_hash,file_path,reason,restored_by) VALUES ({owner.id},{hash},{recovered},'QA',{owner.id})")
        .statement().await?;
    storage::put(recovered, "QA").await?;
    app.get("/dashboard/account-settings")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("profile.available_documents", |keys| keys == ["file_ktp"]);
    app.get("/dashboard/account-settings/documents/file_ktp")
        .acting_as(&owner)
        .await
        .assert_ok();
    app.get("/dashboard/account-settings/documents/file_skb")
        .acting_as(&owner)
        .await
        .assert_not_found();
    app.get("/dashboard/account-settings/academy-documents/qa-doc")
        .acting_as(&owner)
        .await
        .assert_not_found();
    app.get("/dashboard/account-settings/documents/file_ktp")
        .acting_as(&other)
        .await
        .assert_not_found();
    let academy_hash = Sha256::digest(academy.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    db::query!("INSERT INTO user_document_recoveries (user_id,reference_hash,file_path,reason,restored_by) VALUES ({owner.id},{academy_hash},{recovered},'QA',{owner.id})")
        .statement().await?;
    app.get("/dashboard/account-settings/academy-documents/qa-doc")
        .acting_as(&owner)
        .await
        .assert_ok();
    app.get("/dashboard/account-settings/academy-documents/qa-doc")
        .acting_as(&other)
        .await
        .assert_not_found();
    Ok(())
}

async fn provide_required_documents(id: u64) -> laravel::Result<()> {
    laravel::db::query!("UPDATE user_rh SET file_ktp='qa/ktp.png',file_skb='qa/skb.png',file_kta='qa/kta.png',file_kontrak_kerja='qa/contract.png' WHERE id={id}")
        .statement().await?;
    Ok(())
}

#[laravel::test]
async fn account_identity_normalizes_citizen_id_and_requires_documents(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Identity QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let profile = json!({"full_name":"Identity QA","citizen_id":"rh 39iqlc","gender":"Laki-laki",
        "phone":"1234567","birth":"1998-04-28","joined":"2025-01-01","batch":3});
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile.clone())
        .await
        .assert_status(422);
    provide_required_documents(user.id).await?;
    for invalid in ["123456", "ABC12", "IDENTITYQA", "ABC-123"] {
        let mut payload = profile.clone();
        payload["citizen_id"] = json!(invalid);
        app.post("/dashboard/account-settings")
            .acting_as(&user)
            .json(payload)
            .await
            .assert_status(422);
    }
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile)
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":user.id,"citizen_id":"RH39IQLC"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn certificate_upload_requires_issue_date_and_removal_clears_dates(app: Application) -> laravel::Result<()> {
    use laravel::{http::client::Attachment, storage};
    let _disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Certificate QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    provide_required_documents(user.id).await?;
    let fields = [
        ("full_name", "Certificate QA"),
        ("citizen_id", "QACERT123"),
        ("gender", "Laki-laki"),
        ("phone", "1234567"),
        ("birth", "1998-04-28"),
        ("joined", "2025-01-01"),
        ("batch", "3"),
        ("document_names[]", "sertifikat_heli"),
    ];
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .attach("document_files[]", Attachment::fake_image("heli.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":user.id,"sertifikat_heli":null}))
        .await;
    let mut without_validity = fields.to_vec();
    without_validity.extend([
        ("date_names[]", "tanggal_dikeluarkan_sertifikat_heli"),
        ("date_values[]", "2026-01-01"),
    ]);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .attach("document_files[]", Attachment::fake_image("heli.png", 32, 32))
        .form(without_validity)
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":user.id,"sertifikat_heli":null}))
        .await;
    let mut dated = fields.to_vec();
    dated.extend([
        ("date_names[]", "tanggal_dikeluarkan_sertifikat_operasi"),
        ("date_values[]", ""),
        ("date_names[]", "tanggal_dikeluarkan_sertifikat_heli"),
        ("date_values[]", "2026-01-01"),
        ("date_names[]", "sertifikat_heli_valid_from"),
        ("date_values[]", "2026-01-01"),
        ("date_names[]", "sertifikat_heli_valid_until"),
        ("date_values[]", "2026-12-31"),
    ]);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .attach("document_files[]", Attachment::fake_image("heli.png", 32, 32))
        .form(dated)
        .await
        .assert_redirect();
    let row = laravel::db::query!("SELECT sertifikat_heli FROM user_rh WHERE id={user.id}")
        .select_one()
        .await?
        .unwrap();
    let path: Option<String> = row.try_get("sertifikat_heli")?;
    assert!(path.is_some());
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"tanggal_dikeluarkan_sertifikat_heli":"2026-01-01"}),
    )
    .await;
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(json!({
            "full_name":"Certificate QA","citizen_id":"QACERT123","gender":"Laki-laki","phone":"1234567",
            "birth":"1998-04-28","joined":"2025-01-01","batch":3,"remove_documents":["sertifikat_heli"],
            "date_names":["tanggal_dikeluarkan_sertifikat_heli","sertifikat_heli_valid_from"],
            "date_values":["2026-01-01","2026-01-01"]
        }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"sertifikat_heli":null,
        "tanggal_dikeluarkan_sertifikat_heli":null,"sertifikat_heli_valid_from":null}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn academy_documents_are_owned_and_can_be_revised_and_removed(app: Application) -> laravel::Result<()> {
    use laravel::{db, http::client::Attachment, storage};
    let _disk = storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Academy Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        dokumen_lainnya: "legacy/path.png"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Academy Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let base = "/dashboard/account-settings/academy-documents";
    app.post(base)
        .acting_as(&owner)
        .json(json!({"name":"Certificate"}))
        .await
        .assert_status(422);
    app.post(base)
        .acting_as(&owner)
        .attach("file", Attachment::fake_image("certificate.png", 32, 32))
        .form([("name", "Certificate")])
        .await
        .assert_redirect();
    let row = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE id={owner.id}")
        .select_one()
        .await?
        .unwrap();
    let raw: String = row.try_get("dokumen_lainnya")?;
    let docs: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(docs.as_array().unwrap().len(), 2);
    assert_eq!(docs[0]["path"], "legacy/path.png");
    let id = docs[1]["id"].as_str().unwrap();
    let url = format!("{base}/{id}");
    app.get(&url).acting_as(&other).await.assert_not_found();
    app.post(&url)
        .acting_as(&other)
        .form([("name", "Intrusion")])
        .await
        .assert_not_found();
    app.get(&url).acting_as(&owner).await.assert_ok();
    app.post(&url)
        .acting_as(&owner)
        .form([("name", "Renamed")])
        .await
        .assert_redirect();
    let row = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE id={owner.id}")
        .select_one()
        .await?
        .unwrap();
    let raw: String = row.try_get("dokumen_lainnya")?;
    let docs: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(docs[1]["name"], "Renamed");
    app.post(&format!("{url}/delete"))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.get(&url).acting_as(&owner).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn specialist_profile_requires_and_formats_degrees(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let user = create!(UserRh {
        full_name: "Specialist QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    provide_required_documents(user.id).await?;
    db::query!("UPDATE user_rh SET position='specialist' WHERE id={user.id}")
        .statement()
        .await?;
    let mut profile = json!({"full_name":"dr. Specialist QA Sp. B","citizen_id":"QASPECIAL123",
        "gender":"Laki-laki","phone":"1234567","birth":"1998-04-28","joined":"2025-01-01","batch":3});
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile.clone())
        .await
        .assert_status(422);
    profile["specialist_degrees"] = json!("Sp. b, Sp. OG, Sp. B");
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile.clone())
        .await
        .assert_status(422);
    profile["date_names"] = json!(["tanggal_naik_dokter_spesialis"]);
    profile["date_values"] = json!(["2025-01-01"]);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile)
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"full_name":"dr. Specialist QA Sp. B, Sp. OG",
        "specialist_degrees":"Sp. B, Sp. OG"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn account_settings_generates_and_preserves_medical_code(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let user = create!(UserRh {
        full_name: "Code QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    provide_required_documents(user.id).await?;
    let profile = json!({"full_name":"Code QA","citizen_id":"QACODE123","gender":"Laki-laki",
        "phone":"1234567","birth":"1998-04-28","joined":"2025-01-01"});
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile.clone())
        .await
        .assert_status(422);
    let mut with_batch = profile;
    with_batch["batch"] = json!(3);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(with_batch.clone())
        .await
        .assert_redirect();
    let expected = format!("RHC-{:02}03151701", user.id);
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"batch":3,"kode_nomor_induk_rs":expected}),
    )
    .await;
    db::query!("UPDATE user_rh SET kode_nomor_induk_rs='EXISTING' WHERE id={user.id}")
        .statement()
        .await?;
    with_batch["batch"] = json!(4);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(with_batch)
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"batch":3,"kode_nomor_induk_rs":"EXISTING"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn account_settings_updates_only_the_signed_in_profile_and_checks_pin(app: Application) -> laravel::Result<()> {
    let pin = hash::make("8141").await?;
    let user = create!(UserRh {
        full_name: "Account Settings QA",
        password: pin,
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    provide_required_documents(user.id).await?;
    app.get("/dashboard/account-settings")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("AccountSettings");
    let profile = json!({"full_name":"Account Settings QA","citizen_id":"QA123456",
        "gender":"Laki-laki","phone":"1234567","birth":"1998-04-28","joined":"2025-01-01","batch":3,
        "date_names":["sertifikat_heli_valid_from","sertifikat_heli_valid_until"],
        "date_values":["2026-12-01","2026-12-31"]});
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"citizen_id":"QA123456","jenis_kelamin":"Laki-laki"}),
    )
    .await;
    let mut edit = profile.clone();
    edit["phone"] = json!("7654321");
    edit["date_names"] = json!(["tanggal_dikeluarkan_sertifikat_operasi"]);
    edit["date_values"] = json!([""]);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(edit)
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"no_hp_ic":"7654321","sertifikat_heli_valid_from":"2026-12-01",
               "sertifikat_heli_valid_until":"2026-12-31"}),
    )
    .await;
    let mut invalid = profile;
    invalid["old_pin"] = json!("1111");
    invalid["new_pin"] = json!("2222");
    invalid["confirm_pin"] = json!("2222");
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(invalid)
        .await
        .assert_status(422);
    app.get("/dashboard/account-settings/documents/pin")
        .acting_as(&user)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn promotion_dates_are_limited_to_the_current_position_and_role(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let pin = hash::make("8141").await?;
    let user = create!(UserRh {
        full_name: "Promotion Date QA",
        password: pin,
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    provide_required_documents(user.id).await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={user.id}")
        .statement()
        .await?;
    let profile = json!({"full_name":"Promotion Date QA","citizen_id":"QAPROMO1","gender":"Laki-laki",
        "phone":"1234567","birth":"1998-04-28","joined":"2025-01-01","batch":3,
        "date_names":["tanggal_naik_dokter","tanggal_join_manager"],"date_values":["2026-01-01","2026-02-01"]});
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(profile.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"tanggal_naik_dokter":"2026-01-01","tanggal_join_manager":"2026-02-01"}),
    )
    .await;
    let mut forbidden = profile;
    forbidden["date_names"] = json!(["tanggal_naik_dokter_spesialis"]);
    forbidden["date_values"] = json!(["2026-03-01"]);
    app.post("/dashboard/account-settings")
        .acting_as(&user)
        .json(forbidden)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_document_delete_clears_owned_files_and_certificate_dates(app: Application) -> laravel::Result<()> {
    use laravel::{db, storage};
    let disk = storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Legacy Document Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Legacy Document Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "managed-medical-documents/qa-heli.png";
    let academy_path = format!("account-academy/{}/qa.png", owner.id);
    storage::put(path, "QA").await?;
    storage::put(&academy_path, "QA").await?;
    let docs = json!([{"id":"qa-doc","name":"QA","path":academy_path}]).to_string();
    db::query!("UPDATE user_rh SET sertifikat_heli={path},tanggal_dikeluarkan_sertifikat_heli='2026-01-01',sertifikat_heli_valid_from='2026-01-01',sertifikat_heli_valid_until='2027-01-01',dokumen_lainnya={docs} WHERE id={owner.id}")
        .statement().await?;
    let route = "/dashboard/setting_akun_delete_document.php";
    app.post(route)
        .acting_as(&other)
        .form([("doc_field", "sertifikat_heli")])
        .await
        .assert_not_found();
    disk.assert_exists(path).await;
    app.post(route)
        .acting_as(&owner)
        .form([("doc_field", "invalid")])
        .await
        .assert_status(422);
    app.post(route)
        .acting_as(&owner)
        .form([("doc_field", "sertifikat_heli")])
        .await
        .assert_ok();
    app.assert_database_has("user_rh",json!({"id":owner.id,"sertifikat_heli":null,
        "tanggal_dikeluarkan_sertifikat_heli":null,"sertifikat_heli_valid_from":null,"sertifikat_heli_valid_until":null})).await;
    disk.assert_missing(path).await;
    app.post(route)
        .acting_as(&owner)
        .form([("doc_field", "dokumen_lainnya"), ("academy_doc_id", "qa-doc")])
        .await
        .assert_ok();
    disk.assert_missing(&academy_path).await;
    app.post(route)
        .acting_as(&owner)
        .form([("doc_field", "dokumen_lainnya"), ("academy_doc_id", "qa-doc")])
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn legacy_account_form_saves_and_replaces_academy_uploads(app: Application) -> laravel::Result<()> {
    use laravel::{db, http::client::Attachment, storage};
    let disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Legacy Account QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        batch: 3
    })
    .await?;
    provide_required_documents(user.id).await?;
    let route = "/dashboard/setting_akun_action.php";
    let fields = [
        ("full_name", "Legacy Account QA"),
        ("citizen_id", "QA123ABC"),
        ("jenis_kelamin", "Laki-laki"),
        ("no_hp_ic", "1234567"),
        ("tanggal_lahir_ic", "1998-04-28"),
        ("tanggal_masuk", "2025-01-01"),
        ("batch", "3"),
        ("academy_doc_id[]", "new"),
        ("academy_doc_name[]", "QA Certificate"),
        ("academy_doc_delete[]", "0"),
    ];
    app.post(route)
        .acting_as(&user)
        .attach("academy_doc_file[]", Attachment::fake_image("qa.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect();
    let raw: String = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE id={user.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("dokumen_lainnya")?;
    let docs: serde_json::Value = serde_json::from_str(&raw)?;
    let id = docs[0]["id"].as_str().unwrap().to_owned();
    let path = docs[0]["path"].as_str().unwrap().to_owned();
    disk.assert_exists(&path).await;
    app.post(route)
        .acting_as(&user)
        .attach("academy_doc_file[0]", Attachment::fake_image("replacement.png", 32, 32))
        .form([
            ("full_name", "Legacy Account QA"),
            ("citizen_id", "QA123ABC"),
            ("jenis_kelamin", "Laki-laki"),
            ("no_hp_ic", "1234567"),
            ("tanggal_lahir_ic", "1998-04-28"),
            ("tanggal_masuk", "2025-01-01"),
            ("batch", "3"),
            ("academy_doc_id[]", id.as_str()),
            ("academy_doc_name[]", "Updated Certificate"),
            ("academy_doc_delete[]", "0"),
        ])
        .await
        .assert_redirect();
    disk.assert_missing(&path).await;
    let raw: String = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE id={user.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("dokumen_lainnya")?;
    let docs: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(docs[0]["id"], id);
    assert_eq!(docs[0]["name"], "Updated Certificate");
    disk.assert_exists(docs[0]["path"].as_str().unwrap()).await;
    app.post(route)
        .acting_as(&user)
        .attach("academy_doc_file[1]", Attachment::fake_image("second.png", 32, 32))
        .form([
            ("full_name", "Legacy Account QA"),
            ("citizen_id", "QA123ABC"),
            ("jenis_kelamin", "Laki-laki"),
            ("no_hp_ic", "1234567"),
            ("tanggal_lahir_ic", "1998-04-28"),
            ("tanggal_masuk", "2025-01-01"),
            ("batch", "3"),
            ("academy_doc_id[]", id.as_str()),
            ("academy_doc_id[]", "new"),
            ("academy_doc_name[]", "Original"),
            ("academy_doc_name[]", "Second Certificate"),
        ])
        .await
        .assert_redirect();
    let raw: String = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE id={user.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("dokumen_lainnya")?;
    let docs: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(docs[0]["name"], "Original");
    assert_eq!(docs[1]["name"], "Second Certificate");
    Ok(())
}

#[laravel::test]
async fn legacy_quick_save_updates_profile_and_owned_academy_documents(app: Application) -> laravel::Result<()> {
    use laravel::{db, storage};
    let disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Quick Save QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        batch: 3
    })
    .await?;
    provide_required_documents(user.id).await?;
    let path = format!("account-academy/{}/qa.png", user.id);
    storage::put(&path, "QA").await?;
    let docs = json!([{"id":"qa-doc","name":"QA","path":path}]).to_string();
    db::query!("UPDATE user_rh SET dokumen_lainnya={docs} WHERE id={user.id}")
        .statement()
        .await?;
    let route = "/dashboard/setting_akun_quick_save.php";
    let fields = [
        ("full_name", "Quick Save Updated"),
        ("citizen_id", "QA123ABC"),
        ("jenis_kelamin", "Laki-laki"),
        ("no_hp_ic", "1234567"),
        ("tanggal_lahir_ic", "1998-04-28"),
        ("tanggal_masuk", "2025-01-01"),
        ("batch", "3"),
        ("academy_doc_id[]", "qa-doc"),
        ("academy_doc_name[]", "QA"),
        ("academy_doc_delete[]", "1"),
    ];
    let response = app.post(route).acting_as(&user).form(fields).await;
    response.assert_ok();
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(body["ok"], true);
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"full_name":"Quick Save Updated","citizen_id":"QA123ABC"}),
    )
    .await;
    disk.assert_missing(&path).await;
    app.post(route)
        .acting_as(&user)
        .form([
            ("full_name", "Quick Save Updated"),
            ("citizen_id", "QA123ABC"),
            ("jenis_kelamin", "Laki-laki"),
            ("no_hp_ic", "1234567"),
            ("tanggal_lahir_ic", "1998-04-28"),
            ("tanggal_masuk", "2025-01-01"),
            ("batch", "3"),
            ("old_pin", "9999"),
            ("new_pin", "5678"),
            ("confirm_pin", "5678"),
        ])
        .await
        .assert_redirect();
    use laravel::http::client::Attachment;
    app.post(route)
        .acting_as(&user)
        .attach("sertifikat_heli", Attachment::fake_image("heli.png", 32, 32))
        .form([
            ("full_name", "Quick Save Updated"),
            ("citizen_id", "QA123ABC"),
            ("jenis_kelamin", "Laki-laki"),
            ("no_hp_ic", "1234567"),
            ("tanggal_lahir_ic", "1998-04-28"),
            ("tanggal_masuk", "2025-01-01"),
            ("batch", "3"),
            ("tanggal_dikeluarkan_sertifikat_heli", "2026-01-01"),
            ("sertifikat_heli_valid_from", "2026-01-01"),
            ("sertifikat_heli_valid_until", "2027-01-01"),
        ])
        .await
        .assert_ok();
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"sertifikat_heli_valid_until":"2027-01-01"}),
    )
    .await;
    let row = db::query!("SELECT sertifikat_heli FROM user_rh WHERE id={user.id}")
        .select_one()
        .await?
        .unwrap();
    let heli_path: String = row.try_get("sertifikat_heli")?;
    disk.assert_exists(&heli_path).await;
    app.post(route)
        .acting_as(&user)
        .form([
            ("full_name", "Quick Save Updated"),
            ("citizen_id", "QA123ABC"),
            ("jenis_kelamin", "Laki-laki"),
            ("no_hp_ic", "1234567"),
            ("tanggal_lahir_ic", "1998-04-28"),
            ("tanggal_masuk", "2025-01-01"),
            ("batch", "3"),
            ("delete_doc_fields[sertifikat_heli]", "1"),
        ])
        .await
        .assert_ok();
    disk.assert_missing(&heli_path).await;
    app.assert_database_has(
        "user_rh",
        json!({"id":user.id,"sertifikat_heli":null,"sertifikat_heli_valid_until":null}),
    )
    .await;
    Ok(())
}
