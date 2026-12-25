use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn record_team_display_uses_verified_source_names_without_changing_local_members(
    app: Application,
) -> laravel::Result<()> {
    let creator = create!(UserRh {
        full_name: "Local Creator QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Local Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='CREATOR-QA' WHERE id={creator.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET citizen_id='ASSISTANT-QA' WHERE id={assistant.id}")
        .statement()
        .await?;
    let id: i32 = db::query!("INSERT INTO medical_records
        (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id,created_by)
        VALUES ('QA-TEAM','Team Patient QA','PATIENT-QA','QA','standard','minor',{creator.id},{creator.id}) RETURNING id")
        .select_one().await?.unwrap().try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_assistants(medical_record_id,assistant_user_id,sort_order,ems2_verified)
        VALUES ({id},{assistant.id},1,true)"
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO medical_record_source_snapshots(unit_code,source_id,record_code,source_created_at,data)
        VALUES ('roxwood',987655,'QA-TEAM',CURRENT_TIMESTAMP,jsonb_build_object(
          'cells',jsonb_build_array('','QA-TEAM','Team Patient QA','','PATIENT-QA'),
          'team',jsonb_build_array(
            jsonb_build_object('role','Diinput Oleh','name','Source Creator QA','citizen_id','CREATOR-QA'),
            jsonb_build_object('role','Asisten Operasi','name','Source Assistant QA','citizen_id','ASSISTANT-QA'))))"#
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&creator)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.creator_name", "Source Creator QA")
        .equals("record.assistant_names.0", "Source Assistant QA");
    app.get("/dashboard/medical-records?search=Source%20Creator%20QA")
        .acting_as(&creator)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.creator_name", "Source Creator QA")
        .equals("records.0.assistant_names", "Source Assistant QA");
    db::query!(
        r#"UPDATE medical_record_source_snapshots SET data=jsonb_set(
          data,ARRAY['verified_team_names'],jsonb_build_array(
            jsonb_build_object('role','Diinput Oleh','name','Verified Creator QA','citizen_id','CREATOR-QA'),
            jsonb_build_object('role','Asisten Operasi','name','Verified Assistant QA','citizen_id','ASSISTANT-QA')))
          WHERE source_id=987655 AND unit_code='roxwood'"#
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&creator)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.creator_name", "Verified Creator QA")
        .equals("record.assistant_names.0", "Verified Assistant QA");
    db::query!("UPDATE user_rh SET citizen_id='OTHER-QA' WHERE id={assistant.id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&creator)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_names.0", "Local Assistant QA");
    Ok(())
}

#[laravel::test]
async fn resolved_historical_assistants_are_displayed_once_and_remain_in_history(
    app: Application,
) -> laravel::Result<()> {
    let doctor = create!(UserRh {
        full_name: "Resolved Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Resolved Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(
        "INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,doctor_id,created_by)
         VALUES ('Resolved Patient QA','QA','standard','minor',{doctor.id},{doctor.id}) RETURNING id"
    ).select_one().await?.unwrap().try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_assistants(medical_record_id,assistant_user_id,sort_order,ems2_verified)
        VALUES ({id},{assistant.id},1,true)"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO medical_record_unlinked_assistants(medical_record_id,full_name,citizen_id,sort_order,resolved_user_id)
        VALUES ({id},'Resolved Assistant QA','OLD-CITIZEN',1,{assistant.id})").statement().await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_names.0", "Resolved Assistant QA");
    app.get(&format!("/dashboard/medical-records/{id}/edit"))
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.assistant_ids.0", assistant.id as i64)
        .equals("record.historical_assistants", json!([]));
    app.assert_database_has(
        "medical_record_unlinked_assistants",
        json!({"medical_record_id":id,"citizen_id":"OLD-CITIZEN","resolved_user_id":assistant.id}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn editing_a_historical_assistant_preserves_the_source_name(app: Application) -> laravel::Result<()> {
    let doctor = create!(UserRh {
        full_name: "Historical Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    let row = db::query!(
        "INSERT INTO medical_records (patient_name,patient_citizen_id,medical_result_html,visibility_scope,operasi_type,doctor_id,created_by) VALUES ('Historical QA','QAHISTORY','QA','standard','minor',{doctor.id},{doctor.id}) RETURNING id"
    ).select_one().await?.unwrap();
    let id: i32 = row.try_get("id")?;
    db::query!("INSERT INTO medical_record_unlinked_assistants (medical_record_id,full_name,sort_order) VALUES ({id},'Source Assistant QA',1)")
        .statement().await?;
    app.get(&format!("/dashboard/medical-records/{id}/edit"))
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.historical_assistants.0", "Source Assistant QA");
    let form = json!({"patient_name":"Historical QA Updated","patient_citizen_id":"QAHISTORY",
        "patient_occupation":"Civilian","patient_dob":"1990-01-01","patient_gender":"Laki-laki",
        "medical_result_html":"<p>Updated</p>","doctor_id":doctor.id,"operasi_type":"minor"});
    app.post(&format!("/dashboard/medical-records/{id}/update"))
        .acting_as(&doctor)
        .json(form.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_records",
        json!({"id":id,"patient_name":"Historical QA Updated","assistant_id":null}),
    )
    .await;
    app.assert_database_has(
        "medical_record_unlinked_assistants",
        json!({"medical_record_id":id,"full_name":"Source Assistant QA"}),
    )
    .await;
    let other = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,doctor_id,created_by) VALUES ('No History QA','QA','standard','minor',{doctor.id},{doctor.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.post(&format!("/dashboard/medical-records/{other}/update"))
        .acting_as(&doctor)
        .json(form)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn medical_record_search_without_dates_includes_older_records(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Record Search QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!(
        r#"INSERT INTO medical_records (patient_name, medical_result_html, visibility_scope, operasi_type, created_by, created_at)
        VALUES ('Historical Search QA', 'QA', 'standard', 'minor', {user.id}, CURRENT_TIMESTAMP - INTERVAL '30 days')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-records")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecords")
        .equals("default_period", true);
    app.get("/dashboard/medical-records?search=Historical%20Search%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRecords")
        .equals("default_period", false)
        .equals("records.0.patient_name", "Historical Search QA");
    app.get("/dashboard/medical-records?search=Historical%20Search%20QA&from=&to=")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.patient_name", "Historical Search QA");
    app.get("/dashboard/medical-records?from=&to=")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("default_period", false)
        .equals("records.0.patient_name", "Historical Search QA");
    app.get("/dashboard/medical-records?from=2100-01-01&to=2000-01-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("from", "2000-01-01")
        .equals("to", "2100-01-01")
        .equals("records.0.patient_name", "Historical Search QA");
    app.get("/dashboard/medical-records?from=2026-02-30&to=invalid")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("default_period", false)
        .equals("from", "")
        .equals("to", "")
        .equals("records.0.patient_name", "Historical Search QA");
    Ok(())
}

#[laravel::test]
async fn standard_records_are_scoped_to_the_medics_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Roxwood Record QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Alta Record QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let row = db::query!(
        r#"INSERT INTO medical_records
        (patient_name, medical_result_html, visibility_scope, operasi_type, doctor_id)
        VALUES ('Alta Only Search QA', 'QA', 'standard', 'minor', {other.id}) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let id: i32 = row.try_get("id")?;
    app.get("/dashboard/medical-records?search=Alta%20Only%20Search%20QA&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood");
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(&format!("/dashboard/medical-records/{id}/documents/ktp/0"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(&format!("/dashboard/medical-records/{id}/documents/image/-1"))
        .acting_as(&other)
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
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&other)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn standard_record_changes_require_ownership_or_management_and_remote_is_read_only(
    app: Application,
) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Record Owner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let reader = create!(UserRh {
        full_name: "Record Reader QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let executive = create!(UserRh {
        full_name: "Record Executive QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={executive.id}")
        .statement()
        .await?;
    let local = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,visibility_scope,operasi_type,created_by,source_provider)
        VALUES ('Local QA','Report','standard','minor',{owner.id},'local') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let remote = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,visibility_scope,operasi_type,created_by,source_provider)
        VALUES ('Remote QA','Report','standard','minor',{owner.id},'medical_center') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    app.get(&format!("/dashboard/medical-records/{local}"))
        .acting_as(&reader)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("can_modify", false);
    app.get(&format!("/dashboard/medical-records/{local}/edit"))
        .acting_as(&reader)
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/medical-records/{local}/delete"))
        .acting_as(&reader)
        .await
        .assert_forbidden();
    app.get(&format!("/dashboard/medical-records/{local}/edit"))
        .acting_as(&owner)
        .await
        .assert_ok();
    app.get(&format!("/dashboard/medical-records/{local}/edit"))
        .acting_as(&executive)
        .await
        .assert_ok();
    for user in [&owner, &executive] {
        app.get(&format!("/dashboard/medical-records/{remote}/edit"))
            .acting_as(user)
            .await
            .assert_forbidden();
        app.post(&format!("/dashboard/medical-records/{remote}/delete"))
            .acting_as(user)
            .await
            .assert_forbidden();
    }
    app.post(&format!("/dashboard/medical-records/{local}/delete"))
        .acting_as(&executive)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn cross_unit_record_details_follow_account_read_permission(app: Application) -> laravel::Result<()> {
    let reader = create!(UserRh {
        full_name: "Cross Unit Reader QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let author = create!(UserRh {
        full_name: "Cross Unit Author QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let record = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,created_by) VALUES ('Cross Unit QA','Report','standard','minor',{author.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let path = format!("/dashboard/medical-records/{record}");
    app.get(&path).acting_as(&reader).await.assert_not_found();
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={reader.id}")
        .statement()
        .await?;
    app.get(&path).acting_as(&reader).await.assert_not_found();
    app.get(&format!("{path}/edit"))
        .acting_as(&reader)
        .await
        .assert_not_found();
    app.post(&format!("{path}/delete"))
        .acting_as(&reader)
        .await
        .assert_not_found();
    app.get(&path).acting_as(&author).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn medical_center_records_display_verified_legacy_physician_names(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Local Physician QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(
        "INSERT INTO medical_records (record_code,patient_name,patient_citizen_id,medical_result_html,visibility_scope,
          operasi_type,doctor_id,created_by,source_provider)
         VALUES ('QA-PHYSICIAN','Patient QA','QA-CITIZEN','QA','standard','minor',{user.id},{user.id},'medical_center')
         RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    db::query!(
        "INSERT INTO medical_record_source_snapshots(unit_code,source_id,record_code,source_created_at,data)
         VALUES ('roxwood',987654,'QA-PHYSICIAN',CURRENT_TIMESTAMP,
           jsonb_build_object('cells',jsonb_build_array('','','Patient QA','','QA-CITIZEN','','Source Physician QA'),
             'team',jsonb_build_array(jsonb_build_object('role','Dokter DPJP','name','Source Physician QA'))))"
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.doctor_name", "Source Physician QA");
    app.get("/dashboard/medical-records?search=Source%20Physician%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records.0.doctor_name", "Source Physician QA");
    db::query!("UPDATE medical_record_source_snapshots SET identity_conflict=true WHERE source_id=987654 AND unit_code='roxwood'")
        .statement().await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.doctor_name", "Local Physician QA");
    db::query!("UPDATE medical_records SET source_provider=NULL WHERE id={id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET citizen_id='DOCTOR-QA' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!(
        r#"UPDATE medical_record_source_snapshots SET identity_conflict=false,
        data=jsonb_set(data,ARRAY['team','0','citizen_id'],to_jsonb('DOCTOR-QA'::text),true)
        WHERE source_id=987654 AND unit_code='roxwood'"#
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.doctor_name", "Source Physician QA");
    db::query!("UPDATE user_rh SET citizen_id='OTHER-QA' WHERE id={user.id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/medical-records/{id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("record.doctor_name", "Local Physician QA");
    Ok(())
}
