use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn directory_shows_current_roxwood_leaders_only(app: Application) -> laravel::Result<()> {
    let operator = create!(UserRh {
        full_name: "dr. Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    }).await?;
    for (name, role, age) in [("Director QA", "Director", 5), ("Old Deputy", "Vice Director", 3),
                              ("Current Deputy", "Vice Director", 1)] {
        let member = create!(UserRh {
            full_name: name, password: "qa-pin", is_active: 1, is_verified: 1,
            role: role, unit_code: "roxwood"
        }).await?;
        let id = member.id as i32;
        db::query!("UPDATE user_rh SET position='paramedic', updated_at=now()-{age}::int*interval '1 day' WHERE id={id}")
            .statement().await?;
    }
    let operator_id = operator.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={operator_id}").statement().await?;
    app.get("/dashboard/medical-directory").acting_as(&operator).await.assert_ok().assert_inertia()
        .equals("data.summary.total_all", 2)
        .equals("data.staff.0.full_name", "Current Deputy")
        .equals("data.staff.1.full_name", "Director QA");
    Ok(())
}

#[laravel::test]
async fn directory_counts_center_records_only_when_present_in_source_roster(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Roster Membership QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let center_doctor = create!(UserRh {
        full_name: "Center Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO medical_records
        (record_code,source_provider,source_hospital,patient_name,doctor_id,visibility_scope,medical_result_html,operasi_type)
        VALUES ('QA-ROSTER-CENTER','medical_center','roxwood','QA Patient',{center_doctor.id},'standard','QA','minor')"#)
        .statement()
        .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.medical_transactions", 0);
    db::query!(
        "INSERT INTO ems2_roster_record_memberships(source_id,record_code,doctor_user_id,operation_type)
        VALUES (1,'QA-ROSTER-CENTER',{medic.id},'major')"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO ems2_roster_record_assignments(source_id,user_id,role) VALUES (1,{medic.id},'dpjp')")
        .statement()
        .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.medical_transactions", 1)
        .equals("data.staff.0.dpjp_major", 1);
    app.get(&format!("/dashboard/medical-directory/{}/history", medic.id))
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_json_path("0.role", "DPJP")
        .assert_json_path("0.operation_type", "Mayor")
        .assert_json_path("0.doctor_name", "Roster Membership QA");
    Ok(())
}

#[laravel::test]
async fn directory_leave_status_matches_source_date_rules(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Roster Status QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "UPDATE user_rh SET position='paramedic', cuti_status='active',
         cuti_start_date='2099-05-05', cuti_end_date=NULL WHERE id={medic.id}"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.status", "Active");
    db::query!("UPDATE user_rh SET cuti_end_date='2099-05-01' WHERE id={medic.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.status", "Active");
    db::query!("UPDATE user_rh SET cuti_end_date='2099-05-10' WHERE id={medic.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.status", "Leave Scheduled")
        .equals("data.staff.0.status_detail", "Mulai 05 Mei 99");
    Ok(())
}

#[laravel::test]
async fn directory_includes_verified_source_pharmacy_and_duty_history(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Directory History QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO ems2_pharmacy_audit_sales
         (source_id,tx_hash,unit_code,source_unit_code,source_medic_id,local_medic_id,
          medic_name,consumer_name,package_name,price,created_at)
         VALUES (1,'directory-history-1','roxwood','roxwood',100,{medic.id},
                 'Directory History QA','QA','Paket A',2000,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                (2,'directory-history-2','roxwood','roxwood',101,NULL,
                 'Directory History QA','QA','Paket B',5000,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO ems2_work_session_snapshots
         (source_id,source_user_id,local_user_id,unit_code,medic_name,session_start,session_end,duration_seconds)
         VALUES (1,100,{medic.id},'roxwood','Directory History QA','2026-01-01 10:00:00','2026-01-01 12:03:00',7380),
                (2,101,NULL,'roxwood','Directory History QA','2026-01-02 10:00:00','2026-01-02 11:00:00',3600)"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.pharmacy_transactions", 1)
        .equals("data.staff.0.pharmacy_bonus_60", 1200)
        .equals("data.staff.0.duty_hours", "2 jam 3 mnt");
    Ok(())
}

#[laravel::test]
async fn medical_directory_is_scoped_to_authorized_units(app: Application) -> laravel::Result<()> {
    let roxwood = create!(UserRh {
        full_name: "Directory Roxwood QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let alta = create!(UserRh {
        full_name: "Directory Alta QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let director = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let roxwood_id = roxwood.id as i32;
    let alta_id = alta.id as i32;
    let director_id = director.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director_id}").statement().await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id IN ({roxwood_id}, {alta_id})")
        .statement()
        .await?;

    app.get("/dashboard/medical-directory?unit=alta")
        .acting_as(&roxwood)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false)
        .equals("data.summary.total_all", 1);
    app.get("/dashboard/medical-directory")
        .acting_as(&alta)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", false)
        .equals("data.summary.total_all", 1);
    app.get(&format!("/dashboard/medical-directory/{roxwood_id}/history"))
        .acting_as(&alta)
        .await
        .assert_status(404);
    app.get(&format!("/dashboard/medical-directory/{alta_id}/history"))
        .acting_as(&alta)
        .await
        .assert_ok();
    app.get("/dashboard/medical-directory?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true)
        .equals("data.summary.total_all", 1);
    app.get(&format!("/dashboard/medical-directory/{alta_id}/history"))
        .acting_as(&roxwood)
        .await
        .assert_status(404);
    app.get(&format!("/dashboard/medical-directory/{alta_id}/history"))
        .acting_as(&director)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn directory_excludes_only_unchanged_verified_archives(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Roster Archive QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = medic.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO cuti_requests(user_id,request_code,start_date,end_date,days_total,status)
        VALUES ({id},'QA-ARCHIVE-LEAVE',CURRENT_DATE,CURRENT_DATE,1,'approved')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO disciplinary_cases(case_code,subject_user_id,case_name,case_date,total_points,created_by)
        VALUES ('QA-ARCHIVE-CASE',{id},'QA',CURRENT_DATE,3,{id})"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO ems2_roster_archives(kind,local_id,source_code,local_fingerprint,dump_sha256)
        SELECT 'leave',c.id,c.request_code,md5(to_jsonb(c)::text),'qa' FROM cuti_requests c WHERE c.user_id={id}
        UNION ALL
        SELECT 'discipline',c.id,c.case_code,md5(to_jsonb(c)::text),'qa' FROM disciplinary_cases c WHERE c.subject_user_id={id}")
        .statement().await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.leave_total", 0)
        .equals("data.staff.0.disciplinary_cases", 0);
    db::query!("UPDATE cuti_requests SET status='pending' WHERE user_id={id}")
        .statement()
        .await?;
    db::query!("UPDATE disciplinary_cases SET total_points=5 WHERE subject_user_id={id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.staff.0.leave_pending", 1)
        .equals("data.staff.0.disciplinary_cases", 1)
        .equals("data.staff.0.disciplinary_points", 5);
    Ok(())
}

#[laravel::test]
async fn directory_preserves_historical_accounts_and_shows_local_changes(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Historical Roster QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = medic.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO ems2_roster_historical_members(local_id,source_id,profile_fingerprint,dump_sha256)
        SELECT id,123456,ems2_roster_profile_fingerprint(u),'qa' FROM user_rh u WHERE id={id}"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.summary.total_all", 0);
    db::query!("UPDATE user_rh SET position='co_asst' WHERE id={id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-directory")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("data.summary.total_all", 1);
    Ok(())
}
