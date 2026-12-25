use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn consumer_labels_follow_legacy_identifier_rules(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Consumer Labels QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package: i32 =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Labels QA',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    let identity: i64 = db::query!(
        "INSERT INTO identity_master (citizen_id,first_name,last_name) VALUES ('QA123456','QA','Consumer') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    db::query!(r#"INSERT INTO sales (consumer_name,identity_id,medic_name,medic_jabatan,unit_code,package_id,package_name,price,tx_hash)
        VALUES ('Ana',{identity}::integer,'Labels QA','paramedic','roxwood',{package},'QA',100,md5(random()::text)||md5(random()::text)),
               ('123456',NULL,'Labels QA','paramedic','roxwood',{package},'QA',100,md5(random()::text)||md5(random()::text)),
               ('ab-123456',NULL,'Labels QA','paramedic','roxwood',{package},'QA',100,md5(random()::text)||md5(random()::text))"#)
        .statement().await?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('AB123456','QA Profile')")
        .statement()
        .await?;
    app.get("/dashboard/consumers?search=Ana&submitted=1")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("transactions.0.consumer_id", "QA123456")
        .equals("transactions.0.legacy_name", "Ana");
    app.get("/dashboard/consumers?search=123456&range=all")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 3);
    app.get("/dashboard/consumers?search=ab-123456&range=all")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("transactions.0.consumer_id", "AB123456")
        .equals("transactions.0.consumer_name", "QA Profile");
    app.get("/dashboard/consumers?search=123456&range=all&per_page=10")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("transactions.1.consumer_id", "—")
        .equals("transactions.1.legacy_name", "123456");
    Ok(())
}

#[laravel::test]
async fn consumers_use_linked_source_history_without_resurrecting_deleted_sales(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Consumer History QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('History QA',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i32>("id")?;
    let sale = db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,audit_origin)
         VALUES ('LINKEDQA','Medic','Staff','roxwood',{package},'QA',150,md5(random()::text)||md5(random()::text),'legacy') RETURNING id,trim(tx_hash) AS hash"
    ).select_one().await?.unwrap();
    let sale_id: i32 = sale.try_get("id")?;
    let hash: String = sale.try_get("hash")?;
    db::query!(
        "INSERT INTO ems2_pharmacy_audit_sales
         (source_id,tx_hash,unit_code,source_unit_code,medic_name,consumer_name,package_name,price,created_at)
         VALUES (1,{hash},'roxwood','roxwood','Medic','LINKEDQA','QA',100,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                (2,'unlinked-qa','roxwood','roxwood','Medic','UNLINKEDQA','QA',200,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    ).statement().await?;
    db::query!("INSERT INTO ems2_pharmacy_sale_links (source_id,tx_hash,local_sale_id) VALUES (1,{hash},{sale_id})")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,audit_origin)
         VALUES ('STALEQA','Medic','Staff','roxwood',{package},'QA',900,md5(random()::text)||md5(random()::text),'legacy')"
    ).statement().await?;
    app.get("/dashboard/consumers?range=all")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 2)
        .equals("totals.total_price", 350);
    db::query!("DELETE FROM sales WHERE id={sale_id}").statement().await?;
    app.get("/dashboard/consumers?range=all")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 1)
        .equals("totals.total_price", 200);
    Ok(())
}

#[laravel::test]
async fn consumers_are_scoped_to_the_selected_authorized_unit(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Consumer QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let director = create!(UserRh {
        full_name: "Consumer QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let director_id = director.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units = 1 WHERE id = {director_id}")
        .statement()
        .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Consumer QA',100,'alta') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,
        price,original_price,tx_hash) VALUES
        ('QAALTA','QA','paramedic','alta',{package_id},'QA',100,100,md5(random()::text)||md5(random()::text)),
        ('QAROX','QA','paramedic','roxwood',{package_id},'QA',200,200,md5(random()::text)||md5(random()::text))"#
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO consumer_profiles (citizen_id, name, phone_number) VALUES ('QAALTA', 'QA Consumer', '7788990011')"
    )
    .statement()
    .await?;
    app.get("/dashboard/consumers")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("searched", false)
        .equals("total", 0);
    app.get("/dashboard/consumers?range=invalid&from=2026-01-01&to=2026-01-02")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("searched", false)
        .equals("range", "")
        .equals("total", 0);
    app.get("/dashboard/consumers?range=custom&from=invalid&to=2026-01-02")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "filter_error",
            "Format tanggal tidak valid. Pilih kembali tanggal awal dan akhir.",
        )
        .equals("total", 0);
    app.get("/dashboard/consumers?range=all&from=2020-01-01&to=2020-01-02")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("from", "")
        .equals("to", "")
        .equals("total", 1);
    app.get("/dashboard/consumers?search=7788990011")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 1)
        .equals("totals.total_price", 100);
    app.get("/dashboard/consumers?range=custom&from=2026-09-10&to=2026-09-01")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 0);
    app.get("/dashboard/consumers?unit=roxwood&range=all")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("totals.total_price", 100);
    app.get("/dashboard/consumers?unit=roxwood&range=all")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("totals.total_price", 200);
    app.get("/dashboard/consumers?unit=alta&range=all")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("totals.total_price", 200);
    let staff_id = staff.id as i64;
    db::query!("UPDATE user_rh SET position = 'trainee' WHERE id = {staff_id}")
        .statement()
        .await?;
    app.get("/dashboard/consumers")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    db::query!(
        r#"UPDATE user_rh SET position = 'paramedic', cuti_status = 'active',
        cuti_start_date = (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,
        cuti_end_date = (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date WHERE id = {staff_id}"#
    )
    .statement()
    .await?;
    app.get("/dashboard/consumers")
        .acting_as(&staff)
        .await
        .assert_redirect_to("/dashboard/leave-requests");
    Ok(())
}

#[laravel::test]
async fn legacy_consumer_name_correction_is_scoped_and_audited(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Consumer Correction Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Consumer Correction Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package = db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA',100,'roxwood') RETURNING id")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    db::query!("INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,tx_hash) VALUES
        ('Nama Lama','QA','paramedic','roxwood',{package},'QA',100,md5(random()::text)||md5(random()::text)),
        ('Nama Lama','QA','paramedic','roxwood',{package},'QA',100,md5(random()::text)||md5(random()::text)),
        ('Nama Lama','QA','paramedic','alta',{package},'QA',100,md5(random()::text)||md5(random()::text))")
        .statement().await?;
    let payload = json!({"unit":"roxwood","old_name":"Nama Lama","new_name":"Nama Baru"});
    let path = "/dashboard/consumers/name-correction";
    app.post(path)
        .acting_as(&staff)
        .json(payload.clone())
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"unit":"alta","old_name":"Nama Lama","new_name":"Nama Baru"}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(payload.clone())
        .await
        .assert_redirect();
    let row = db::query!("SELECT count(*) AS n FROM sales WHERE unit_code='roxwood' AND consumer_name='Nama Baru'")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<i64>("n")?, 2);
    app.assert_database_has("sales", json!({"unit_code":"alta","consumer_name":"Nama Lama"}))
        .await;
    app.assert_database_has(
        "farmasi_activities",
        json!({"unit_code":"roxwood","activity_type":"consumer_name_correction"}),
    )
    .await;
    app.post(path)
        .acting_as(&manager)
        .json(payload)
        .await
        .assert_status(422);
    db::query!("INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,tx_hash) VALUES ('NOVA','QA','paramedic','roxwood',{package},'QA',100,md5(random()::text)||md5(random()::text))")
        .statement()
        .await?;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"unit":"roxwood","old_name":"NOVA","new_name":"NOVAA"}))
        .await
        .assert_redirect();
    app.assert_database_has("sales", json!({"unit_code":"roxwood","consumer_name":"NOVAA"}))
        .await;
    let legacy = "/actions/koreksi_nama_konsumen.php";
    app.post(legacy)
        .acting_as(&staff)
        .form([("old_name", "NOVAA"), ("new_name", "NOVAB")])
        .await
        .assert_forbidden();
    app.post(legacy)
        .acting_as(&manager)
        .form([("old_name", "NOVAA"), ("new_name", "NOVAB")])
        .await
        .assert_ok()
        .assert_see("OK|1");
    app.assert_database_has("sales", json!({"unit_code":"roxwood","consumer_name":"NOVAB"}))
        .await;
    app.assert_database_has("sales", json!({"unit_code":"alta","consumer_name":"Nama Lama"}))
        .await;
    app.post(legacy)
        .acting_as(&manager)
        .form([("old_name", "NOVAB"), ("new_name", "NOVAB")])
        .await
        .assert_ok()
        .assert_see("Nama sama");
    Ok(())
}

#[laravel::test]
async fn legacy_consumer_search_preserves_query_and_dates(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Legacy Consumer Search",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/konsumen.php?q=QA123&search=1&range=custom&start_date=2026-01-01&end_date=2026-01-31")
        .acting_as(&staff)
        .await
        .assert_redirect_to("/dashboard/consumers?search=QA123&from=2026-01-01&to=2026-01-31&range=custom&submitted=1");
    app.get("/dashboard/konsumen.php?search=1&range=all")
        .acting_as(&staff)
        .await
        .assert_redirect_to("/dashboard/consumers?range=all&submitted=1");
    Ok(())
}

#[laravel::test]
async fn consumer_selection_follows_session_and_rechecks_permission(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = director.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units=1,division='General Affair' WHERE id={id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Programmer Roxwood","pin":"1234"}))
        .await;
    let selected = app.get("/dashboard?unit=alta").with_cookies_from(&login).await;
    selected.assert_ok();
    app.get("/dashboard/consumers?range=all")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta");
    let blacklist = app
        .post("/dashboard/blacklist_names.php")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"action":"create","consumer_name":"SESSIONQA123","note":"QA"}))
        .await;
    blacklist.assert_redirect();
    app.assert_database_has(
        "consumer_blacklist",
        json!({"consumer_name_key":"SESSIONQA123","unit_code":"alta"}),
    )
    .await;
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={id}")
        .statement()
        .await?;
    app.get("/dashboard/consumers?unit=alta&range=all")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood");
    Ok(())
}

#[laravel::test]
async fn committee_verifies_missing_buyers_and_resolved_profiles_disappear(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Komdis",
        password: "qa-test",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let url = "/dashboard/consumers/missing-profiles";
    let check = "/dashboard/consumers/missing-profiles/check";
    let payload = json!({"unit":"roxwood","citizen_id":"QA123456","result":"verified"});
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={user.id}")
        .statement()
        .await?;
    app.get(url)
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post(check)
        .acting_as(&user)
        .json(payload.clone())
        .await
        .assert_forbidden();
    db::query!("UPDATE user_rh SET division='Disciplinary Committee' WHERE id={user.id}")
        .statement()
        .await?;
    let package: i32 =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Test',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    db::query!(r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,qty_bandage,tx_hash,created_at)
        VALUES ('QA123456','First','Staff','roxwood',{package},'Old',100,2,repeat(md5(random()::text),2),now()-interval '1 day'),
               ('QA123456','Second','Staff','roxwood',{package},'Test',100,3,repeat(md5(random()::text),2),now())"#).statement().await?;
    app.get(url)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("buyers.0.seller", "Second")
        .equals("buyers.0.items", "Test · 3 Bandage")
        .equals("buyers.0.purchases", 2);
    app.post(check).acting_as(&user).json(payload.clone()).await.assert_ok();
    app.get(url)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("buyers.0.result", "verified");
    app.post(check)
        .acting_as(&user)
        .json(json!({"unit":"roxwood","citizen_id":"QA123456","result":"retry"}))
        .await
        .assert_ok();
    db::query!("INSERT INTO consumer_profiles(citizen_id,name) VALUES ('QA123456','QA Consumer')")
        .statement()
        .await?;
    app.get(url)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("buyers", json!([]));
    app.post(check).acting_as(&user).json(payload).await.assert_status(409);
    Ok(())
}
