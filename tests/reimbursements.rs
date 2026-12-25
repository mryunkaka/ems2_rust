use app::models::UserRh;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn reimbursement_calendar_filters_follow_jakarta_dates(app: Application) -> laravel::Result<()> {
    let staff = create_user("Calendar Reimbursement QA", "Staff").await?;
    laravel::db::query!(
        r#"INSERT INTO reimbursements
        (reimbursement_code,billing_source_type,billing_source_name,item_name,qty,price,amount,status,created_by,created_at)
        SELECT code,'toko','QA','Item',1,10,10,'submitted',{staff.id},
          (((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - days) + TIME '12:00') AT TIME ZONE 'Asia/Jakarta'
        FROM (VALUES ('CAL-TODAY',0),('CAL-YESTERDAY',1),('CAL-OLDER',8)) AS fixture(code,days)"#
    ).statement().await?;
    app.get("/dashboard/reimbursements?range=today")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("reimbursements.0.code", "CAL-TODAY")
        .missing("reimbursements.1");
    app.get("/dashboard/reimbursements?range=yesterday")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("reimbursements.0.code", "CAL-YESTERDAY")
        .missing("reimbursements.1");
    app.get("/dashboard/reimbursements?range=last7")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("reimbursements.0.code", "CAL-TODAY")
        .equals("reimbursements.1.code", "CAL-YESTERDAY")
        .missing("reimbursements.2");
    app.get("/dashboard/reimbursements?range=month1")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("reimbursements.0.code", "CAL-TODAY");
    app.get("/dashboard/reimbursements?range=custom&from=2020-01-02&to=2020-01-01")
        .acting_as(&staff)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn legacy_reimbursement_form_preserves_code_and_protects_group_ownership(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let staff = create_user("Legacy Form Staff", "Staff").await?;
    let other = create_user("Legacy Form Other", "Staff").await?;
    let manager = create_user("Legacy Form Manager", "Manager").await?;
    let fields = [
        ("reimbursement_code", "REIMB-20261219-103000"),
        ("billing_source_type", "restoran"),
        ("billing_source_name", "QA Kitchen"),
        ("item_name", "Lunch"),
        ("qty", "2"),
        ("price", "15"),
    ];
    app.post("/dashboard/reimbursement_action.php")
        .acting_as(&staff)
        .attach("receipt_file", Attachment::fake_image("receipt.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect_to("/dashboard/reimbursements?range=week4");
    app.post("/dashboard/reimbursement_action.php")
        .acting_as(&staff)
        .form(fields)
        .await
        .assert_redirect();
    app.post("/dashboard/reimbursement_action.php")
        .acting_as(&other)
        .json(
            json!({"reimbursement_code":"REIMB-20261219-103000","billing_source_type":"restoran",
            "billing_source_name":"QA Kitchen","item_name":"Other","qty":1,"price":"1"}),
        )
        .await
        .assert_status(422);
    app.post("/dashboard/reimbursement_pay.php")
        .acting_as(&manager)
        .form([("code", "REIMB-20261219-103000")])
        .await
        .assert_ok();
    app.post("/dashboard/reimbursement_action.php")
        .acting_as(&staff)
        .json(
            json!({"reimbursement_code":"REIMB-20261219-103000","billing_source_type":"restoran",
            "billing_source_name":"QA Kitchen","item_name":"Late","qty":1,"price":"1"}),
        )
        .await
        .assert_status(422);
    let count = laravel::db::query!("SELECT COUNT(*)::bigint AS count FROM reimbursements WHERE reimbursement_code='REIMB-20261219-103000' AND status='paid'")
        .select_one().await?.or_abort(500)?.try_get::<i64>("count")?;
    assert_eq!(count, 2);
    Ok(())
}

#[laravel::test]
async fn legacy_reimbursement_actions_apply_roles_to_entire_code(app: Application) -> laravel::Result<()> {
    let staff = create_user("Legacy Reimbursement Staff", "Staff").await?;
    let manager = create_user("Legacy Reimbursement Manager", "Manager").await?;
    let director = create_user("Legacy Reimbursement Director", "Director").await?;
    let creator = staff.id as i64;
    laravel::db::query!(
        r#"INSERT INTO reimbursements
        (reimbursement_code,billing_source_type,billing_source_name,item_name,qty,price,amount,status,created_by)
        VALUES ('QA-LEGACY','toko','QA','First',1,10,10,'submitted',{creator}),
               ('QA-LEGACY','toko','QA','Second',1,20,20,'submitted',{creator})"#
    )
    .statement()
    .await?;
    app.post("/dashboard/reimbursement_pay.php")
        .form([("code", "QA-LEGACY")])
        .await
        .assert_redirect_to("/login");
    app.post("/dashboard/reimbursement_pay.php")
        .acting_as(&staff)
        .form([("code", "QA-LEGACY")])
        .await
        .assert_forbidden();
    app.post("/dashboard/reimbursement_pay.php")
        .acting_as(&manager)
        .form([("code", "QA-LEGACY")])
        .await
        .assert_ok();
    let paid = laravel::db::query!(
        "SELECT COUNT(*)::bigint AS count FROM reimbursements WHERE reimbursement_code='QA-LEGACY' AND status='paid'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("count")?;
    assert_eq!(paid, 2);
    app.post("/dashboard/reimbursement_delete.php")
        .acting_as(&manager)
        .form([("code", "QA-LEGACY")])
        .await
        .assert_forbidden();
    app.post("/dashboard/reimbursement_delete.php")
        .acting_as(&director)
        .form([("code", "QA-LEGACY")])
        .await
        .assert_ok();
    app.post("/dashboard/reimbursement_delete.php")
        .acting_as(&director)
        .form([("code", "QA-LEGACY")])
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn reimbursements_validate_amounts_and_protect_payments_and_receipts(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let staff = create_user("Reimbursement QA Staff", "Staff").await?;
    let manager = create_user("Reimbursement QA Manager", "Manager").await?;
    let director = create_user("Reimbursement QA Director", "Director").await?;
    let other = create_user("Reimbursement QA Other", "Staff").await?;
    app.get("/dashboard/reimbursements").await.assert_redirect_to("/login");
    app.post("/dashboard/reimbursements")
        .acting_as(&staff)
        .attach("receipt_file", Attachment::fake_image("receipt.png", 32, 32))
        .form([
            ("billing_source_type", "restoran"),
            ("billing_source_name", "QA Restaurant"),
            ("item_name", "Lunch"),
            ("qty", "3"),
            ("price", "12.50"),
        ])
        .await
        .assert_redirect();
    let row = laravel::db::query!("SELECT id, amount::text AS amount FROM reimbursements WHERE item_name = 'Lunch'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i64 = row.try_get("id")?;
    let amount: String = row.try_get("amount")?;
    assert_eq!(amount, "37.50");
    laravel::db::query!(r#"INSERT INTO reimbursements (reimbursement_code,billing_source_type,billing_source_name,
        item_name,qty,price,amount,status,created_by,created_at)
        SELECT reimbursement_code,billing_source_type,billing_source_name,'Second item',1,2,2,status,created_by,created_at
        FROM reimbursements WHERE id={id}"#).statement().await?;
    app.get("/dashboard/reimbursements?range=week4")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reimbursements")
        .equals("reimbursements.0.total", "39.50");
    app.get("/dashboard/reimbursements")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("range", "week3");
    let receipt = format!("/dashboard/reimbursements/{id}/receipt");
    let pay = format!("/dashboard/reimbursements/{id}/pay");
    let delete = format!("/dashboard/reimbursements/{id}/delete");
    app.get(&receipt).acting_as(&other).await.assert_ok();
    app.get(&receipt).acting_as(&staff).await.assert_ok();
    app.post(&pay).acting_as(&staff).await.assert_forbidden();
    app.post(&pay).acting_as(&manager).await.assert_redirect();
    app.post(&delete).acting_as(&staff).await.assert_forbidden();
    app.post(&delete).acting_as(&manager).await.assert_forbidden();
    app.post(&delete).acting_as(&director).await.assert_redirect();
    app.get(&receipt).acting_as(&manager).await.assert_not_found();
    app.post("/dashboard/reimbursements")
        .acting_as(&staff)
        .json(json!({
            "billing_source_type": "toko", "billing_source_name": "QA", "item_name": "Invalid",
            "qty": 2, "price": "-1"
        }))
        .await
        .assert_status(422);
    app.get("/dashboard/reimbursements?range=custom&from=2026-01-01&to=2026-12-31")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reimbursements")
        .has("reimbursements");
    Ok(())
}

async fn create_user(full_name: &str, role: &str) -> laravel::Result<UserRh> {
    create!(UserRh {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code: "roxwood"
    })
    .await
}

#[laravel::test]
async fn new_reimbursements_use_unique_source_format_codes(app: Application) -> laravel::Result<()> {
    let staff = create_user("Reimbursement Code QA", "Staff").await?;
    let fields = [
        ("billing_source_type", "toko"),
        ("billing_source_name", "QA"),
        ("item_name", "Item"),
        ("qty", "1"),
        ("price", "10"),
    ];
    for _ in 0..2 {
        app.post("/dashboard/reimbursements")
            .acting_as(&staff)
            .form(fields)
            .await
            .assert_redirect_to("/dashboard/reimbursements");
    }
    let row = laravel::db::query!(
        "SELECT count(DISTINCT reimbursement_code)::bigint AS total,
                bool_and(reimbursement_code ~ '^REIMB-[0-9]{{8}}-[0-9]{{6}}$') AS valid
         FROM reimbursements WHERE created_by={staff.id}"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<i64>("total")?, 2);
    assert!(row.try_get::<bool>("valid")?);
    Ok(())
}

#[laravel::test]
async fn restored_legacy_receipts_are_visible_only_for_safe_registered_paths(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let staff = create_user("Receipt Restore QA", "Staff").await?;
    let path = "storage/reimbursements/REIMB-20261220-120000/receipt.png";
    disk.put(path, b"synthetic receipt".as_slice()).await?;
    let row = laravel::db::query!(r#"INSERT INTO reimbursements
        (reimbursement_code,billing_source_type,billing_source_name,item_name,qty,price,amount,status,created_by,receipt_file)
        VALUES ('QA-RESTORED','toko','QA','Receipt',1,1,1,'submitted',{staff.id},{path})
        RETURNING id"#).select_one().await?.or_abort(500)?;
    let id: i64 = row.try_get("id")?;
    app.get("/dashboard/reimbursements?range=week4")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("reimbursements.0.items.0.local_receipt", true);
    app.get(&format!("/dashboard/reimbursements/{id}/receipt"))
        .acting_as(&staff)
        .await
        .assert_ok();
    let unsafe_path = "storage/reimbursements/../receipt.png";
    laravel::db::query!("UPDATE reimbursements SET receipt_file={unsafe_path} WHERE id={id}")
        .statement()
        .await?;
    app.get(&format!("/dashboard/reimbursements/{id}/receipt"))
        .acting_as(&staff)
        .await
        .assert_not_found();
    Ok(())
}
