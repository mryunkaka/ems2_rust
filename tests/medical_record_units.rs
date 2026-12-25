use app::models::UserRh;
use laravel::db;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_assistant_fallback_is_visible_and_yields_to_team(app: Application) -> laravel::Result<()> {
    let doctor = create!(UserRh {
        full_name: "Legacy Fallback Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Legacy Fallback Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let replacement = create!(UserRh {
        full_name: "Legacy Team Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(
        r#"INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,assistant_id,created_by,operasi_type,visibility_scope)
           VALUES ('Fallback QA','QA',{doctor.id},{assistant.id},{doctor.id},'minor','standard') RETURNING id"#
    ).select_one().await?.unwrap().try_get("id")?;
    let detail = format!("/dashboard/medical-records/{id}");
    let edit = format!("{detail}/edit");
    app.get(&detail)
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_names.0", "Legacy Fallback Assistant QA");
    app.get(&edit)
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_ids.0", assistant.id as i64);
    db::query!("INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id,sort_order) VALUES ({id},{replacement.id},1)")
        .statement().await?;
    app.get(&detail)
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_names.0", "Legacy Team Assistant QA");
    app.get(&edit)
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_ids.0", replacement.id as i64);
    Ok(())
}

#[laravel::test]
async fn archived_source_records_are_inaccessible_through_standard_and_forensic_routes(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Archived Source QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,created_by,operasi_type,source_provider,
         source_hospital,remote_record_id,visibility_scope)
        VALUES ('QA Archived','QA',{user.id},{user.id},'minor','ems2','roxwood','987654','source_archived')
        RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(&format!("/dashboard/medical-records/{id}/edit"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.post(&format!("/dashboard/medical-records/{id}/delete"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(&format!("/dashboard/forensic/medical-records/{id}/edit"))
        .acting_as(&user)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn deleting_standard_record_cleans_only_unshared_local_documents(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let owner = create!(UserRh {
        full_name: "Record Delete Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Record Delete Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    disk.put("medical_records/ktp/qa.png", b"QA".as_slice()).await?;
    disk.put("medical_records/mri/shared.png", b"QA".as_slice()).await?;
    disk.put("medical_records/mri/extra.png", b"QA".as_slice()).await?;
    let id: i32 = db::query!(r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,created_by,operasi_type,ktp_file_path,mri_file_path)
        VALUES ('QA Delete','QA',{owner.id},{owner.id},'minor','medical_records/ktp/qa.png','medical_records/mri/shared.png')
        RETURNING id"#).select_one().await?.unwrap().try_get("id")?;
    db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,created_by,operasi_type,mri_file_path)
        VALUES ('QA Shared','QA',{owner.id},{owner.id},'minor','medical_records/mri/shared.png')"#
    )
    .statement()
    .await?;
    db::query!("INSERT INTO medical_record_supporting_images (medical_record_id,file_path) VALUES ({id},'medical_records/mri/extra.png')")
        .statement().await?;
    let url = format!("/dashboard/medical-records/{id}/delete");
    app.post(&url).acting_as(&other).await.assert_forbidden();
    disk.assert_exists("medical_records/ktp/qa.png").await;
    app.post(&url).acting_as(&owner).await.assert_redirect();
    disk.assert_missing("medical_records/ktp/qa.png").await;
    disk.assert_missing("medical_records/mri/extra.png").await;
    disk.assert_exists("medical_records/mri/shared.png").await;
    app.post(&url).acting_as(&owner).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn medical_record_form_offers_staff_from_the_account_unit(app: Application) -> laravel::Result<()> {
    let alta = create!(UserRh {
        full_name: "Alta Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let roxwood = create!(UserRh {
        full_name: "Roxwood Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let alta_id = alta.id as i32;
    let roxwood_id = roxwood.id as i32;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id IN ({alta_id}, {roxwood_id})")
        .statement()
        .await?;
    app.get("/dashboard/medical-records/create")
        .acting_as(&alta)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("options.doctors.0.full_name", "Alta Doctor QA")
        .equals("options.assistants.0.full_name", "Alta Doctor QA");
    app.get("/dashboard/medical-records/create")
        .acting_as(&roxwood)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("options.doctors.0.full_name", "Roxwood Doctor QA");
    Ok(())
}

#[laravel::test]
async fn dump_assistant_history_does_not_replace_active_team(app: Application) -> laravel::Result<()> {
    let doctor = create!(UserRh {
        full_name: "Archive Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Active Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,assistant_id,created_by,operasi_type,visibility_scope)
        VALUES ('Archive Patient QA','QA',{doctor.id},{assistant.id},{doctor.id},'minor','standard') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    db::query!(
        r#"INSERT INTO ems2_dump_assistant_archive
        (source_link_id,source_record_id,source_user_id,medical_record_id,full_name,sort_order,record_identity_hash)
        SELECT 987654,987654,987654,id,'Historical Assistant QA',1,
          encode(sha256(convert_to(jsonb_build_array(record_code,patient_name,patient_citizen_id)::text,'UTF8')),'hex')
        FROM medical_records WHERE id={id}"#
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_names.0", "Active Assistant QA")
        .equals("record.dump_assistant_history.0", "Historical Assistant QA");
    app.get(&format!("/dashboard/medical-records/{id}/edit"))
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_ids.0", assistant.id as i64);
    db::query!("UPDATE medical_records SET patient_name='Changed Patient QA' WHERE id={id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.dump_assistant_history", json!([]));
    Ok(())
}
