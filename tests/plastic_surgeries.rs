use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn plastic_supervisors_use_normalized_positions_in_their_unit(app: Application) -> laravel::Result<()> {
    let applicant = create!(UserRh {
        full_name: "Plastic Alias Applicant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let supervisor = create!(UserRh {
        full_name: "Plastic Alias Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Plastic Alias Outsider",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='Co. Asst' WHERE id={supervisor.id} OR id={outsider.id}")
        .statement()
        .await?;
    app.get("/dashboard/plastic-surgeries")
        .acting_as(&applicant)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.name", "Plastic Alias Supervisor")
        .equals("medics.0.position", "co_asst");
    app.post("/dashboard/plastic-surgeries")
        .acting_as(&applicant)
        .json(json!({"tanggal":"2026-12-20","jenis_operasi":"Suntik Putih",
            "id_penanggung_jawab":outsider.id,"alasan":"QA"}))
        .await
        .assert_status(422);
    app.post("/dashboard/plastic-surgeries")
        .acting_as(&applicant)
        .json(json!({"tanggal":"2026-12-20","jenis_operasi":"Suntik Putih",
            "id_penanggung_jawab":supervisor.id,"alasan":"QA"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_inbox", json!({"user_id":supervisor.id,"type":"operasi"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_plastic_forms_share_review_permissions_and_get_never_approves(app: Application) -> laravel::Result<()> {
    let applicant = create!(UserRh {
        full_name: "Plastic Legacy Applicant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let reviewer = create!(UserRh {
        full_name: "Plastic Legacy Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='co_asst' WHERE id={reviewer.id}")
        .statement()
        .await?;
    let path = "/dashboard/operasi_plastik_action.php";
    app.post(path).json(json!({})).await.assert_status(401);
    app.post(path)
        .acting_as(&applicant)
        .form([
            ("tanggal", "2099-01-01"),
            ("jenis_operasi", "Suntik Putih"),
            ("id_penanggung_jawab", &reviewer.id.to_string()),
            ("alasan", "Keperluan QA"),
        ])
        .await
        .assert_redirect();
    let row = laravel::db::query!("SELECT id FROM medic_operasi_plastik WHERE id_user={applicant.id}")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    app.get(&format!("{path}?action=approve&id={id}"))
        .acting_as(&reviewer)
        .await
        .assert_redirect_to(&format!("/dashboard/plastic-surgeries?review={id}"));
    app.assert_database_has("medic_operasi_plastik", json!({"id":id,"status":"pending"}))
        .await;
    app.post(path)
        .acting_as(&applicant)
        .json(json!({"action":"approve","id":id}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&reviewer)
        .json(json!({"action":"reject","id":id}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medic_operasi_plastik",
        json!({"id":id,"status":"rejected","approved_by":reviewer.id}),
    )
    .await;
    app.post(path)
        .acting_as(&reviewer)
        .json(json!({"action":"approve","id":id}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn plastic_surgery_reasons_follow_viewer_position(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Plastic Reason QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let supervisor = create!(UserRh {
        full_name: "Plastic Reason QA Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='co_asst' WHERE id={supervisor.id}")
        .statement()
        .await?;
    app.post("/dashboard/plastic-surgeries")
        .acting_as(&medic)
        .json(json!({
            "tanggal":"2026-12-17", "jenis_operasi":"Suntik Putih",
            "id_penanggung_jawab":supervisor.id, "alasan":"Private QA reason"
        }))
        .await
        .assert_redirect();
    laravel::db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    app.get("/dashboard/plastic-surgeries")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.can_view_reason", false)
        .equals("rows.0.reason", json!(null));
    app.get("/dashboard/plastic-surgeries")
        .acting_as(&supervisor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.can_view_reason", true)
        .equals("rows.0.reason", "Private QA reason");
    Ok(())
}

#[laravel::test]
async fn plastic_surgery_review_is_scoped_and_single_use(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Plastic QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let supervisor = create!(UserRh {
        full_name: "Plastic QA Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Plastic QA Outsider",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "other"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='co_asst' WHERE id={supervisor.id}")
        .statement()
        .await?;
    app.get("/dashboard/plastic-surgeries")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/plastic-surgeries")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PlasticSurgeries");
    app.post("/dashboard/plastic-surgeries")
        .acting_as(&medic)
        .json(json!({
          "tanggal":"2026-12-17","jenis_operasi":"Rekonstruksi Wajah",
          "id_penanggung_jawab":supervisor.id,"alasan":"QA"
        }))
        .await
        .assert_redirect();
    app.assert_database_has("user_inbox", json!({"user_id":supervisor.id,"type":"operasi"}))
        .await;
    app.post("/dashboard/plastic-surgeries")
        .acting_as(&medic)
        .json(json!({"tanggal":"2026-12-17","jenis_operasi":"Suntik Putih",
            "id_penanggung_jawab":supervisor.id,"alasan":"Duplicate QA"}))
        .await
        .assert_status(422);
    let count = laravel::db::query!("SELECT COUNT(*)::bigint AS n FROM medic_operasi_plastik WHERE id_user={medic.id}")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("n")?;
    assert_eq!(count, 1);
    let row = laravel::db::query!("SELECT id FROM medic_operasi_plastik WHERE id_user={medic.id}")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    let url = format!("/dashboard/plastic-surgeries/{id}/review");
    app.post(&url)
        .acting_as(&outsider)
        .json(json!({"status":"approved"}))
        .await
        .assert_forbidden();
    app.post(&url)
        .acting_as(&supervisor)
        .json(json!({"status":"approved"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medic_operasi_plastik",
        json!({"id":id,"status":"approved","approved_by":supervisor.id}),
    )
    .await;
    app.post(&url)
        .acting_as(&supervisor)
        .json(json!({"status":"rejected"}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn active_leave_blocks_plastic_surgery_access_and_changes(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Plastic Leave QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET cuti_status='active',
         cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,
         cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date WHERE id={medic.id}"
    )
    .statement()
    .await?;
    for path in [
        "/dashboard/plastic-surgeries",
        "/dashboard/medical-records",
        "/dashboard/pharmacy-summary",
        "/dashboard/consumers",
        "/dashboard/medical-ranking",
        "/dashboard/web-work-hours",
    ] {
        app.get(path)
            .acting_as(&medic)
            .await
            .assert_redirect_to("/dashboard/leave-requests");
    }
    app.get("/dashboard/leave-requests").acting_as(&medic).await.assert_ok();
    app.post("/dashboard/plastic-surgeries")
        .acting_as(&medic)
        .json(json!({"tanggal":"2026-12-17","jenis_operasi":"Suntik Putih",
            "id_penanggung_jawab":medic.id,"alasan":"QA leave"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/plastic-surgeries/1/review")
        .acting_as(&medic)
        .json(json!({"status":"approved"}))
        .await
        .assert_forbidden();
    Ok(())
}
