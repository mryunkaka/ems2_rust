use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn ranking_includes_source_history_and_respects_local_edits_and_deletions(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Ranking History QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO ems2_pharmacy_audit_sales
         (source_id,tx_hash,unit_code,source_unit_code,source_medic_id,medic_name,medic_jabatan,
          consumer_name,package_name,price,qty_bandage,qty_ifaks,qty_painkiller,created_at)
         VALUES (1,'rank-source-1','roxwood','roxwood',101,'Same Name','Doctor','QA','Paket A',200,2,1,0,
                 CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                (2,'rank-source-2','roxwood','roxwood',102,'Same Name','Nurse','QA','Paket B',100,1,0,0,
                 CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                (3,'rank-source-3','alta','alta',103,'Other Unit','Doctor','QA','Paket A',900,1,0,0,
                 CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
                (4,'rank-source-4','roxwood',NULL,104,'Unassigned Unit','Doctor','QA','Paket A',800,1,0,0,
                 CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-ranking")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.position", "Doctor")
        .equals("rows.1.position", "Nurse")
        .equals("totals.transaction_count", 2)
        .equals("totals.total_price", 300);
    let package = db::query!(
        "INSERT INTO packages (name,price,unit_code) VALUES ('Ranking Linked QA',250,'roxwood') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let package_id: i32 = package.try_get("id")?;
    let sale = db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,
         qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
         VALUES ('QA','Updated Name','Specialist','roxwood',{package_id},'Paket A',250,3,1,0,
         'rank-source-1','legacy',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let sale_id: i32 = sale.try_get("id")?;
    db::query!(
        "INSERT INTO ems2_pharmacy_sale_links (source_id,tx_hash,local_sale_id) VALUES (1,'rank-source-1',{sale_id})"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-ranking")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.position", "Specialist")
        .equals("totals.total_price", 350);
    db::query!("DELETE FROM sales WHERE id={sale_id}").statement().await?;
    app.get("/dashboard/medical-ranking")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("totals.transaction_count", 1)
        .equals("totals.total_price", 100);
    Ok(())
}

#[laravel::test]
async fn ranking_denies_trainee_even_with_direct_url(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Ranking Trainee QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='training' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-ranking")
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/ranking.php")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");
    Ok(())
}

#[laravel::test]
async fn ranking_respects_unit_access_and_counts_partial_items(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Ranking QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let director = create!(UserRh {
        full_name: "Ranking QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/medical-ranking?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false);
    let director_id = director.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director_id}")
        .statement()
        .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Ranking QA',100,'alta') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,
        price,original_price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
        VALUES ('QA','Ranking Alta','paramedic','alta',{package_id},'QA',100,100,3,2,0,
          md5(random()::text) || md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
        ('QA','Ranking Roxwood','paramedic','roxwood',{package_id},'QA',200,200,1,1,1,
          md5(random()::text) || md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-ranking?unit=roxwood")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalRanking")
        .equals("unit", "alta")
        .equals("can_choose_unit", false)
        .equals("totals.item_count", 5);
    app.get("/dashboard/medical-ranking?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true)
        .equals("totals.total_price", 100);
    app.get("/dashboard/medical-ranking?unit=roxwood")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("totals.total_price", 200);
    Ok(())
}

#[laravel::test]
async fn ranking_groups_by_medic_id_and_floors_each_bonus(app: Application) -> laravel::Result<()> {
    let first = create!(UserRh {
        full_name: "Ranking First Account",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let second = create!(UserRh {
        full_name: "Ranking Second Account",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Ranking QA',101,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,
            price,original_price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
        VALUES ('QA','A Same',{first.id},'Staff','roxwood',{package_id},'QA',101,101,1,0,0,
            md5(random()::text) || md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
        ('QA','Z Same',{first.id},'Director','roxwood',{package_id},'QA',101,101,1,0,0,
            md5(random()::text) || md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
        ('QA','Z Same',{second.id},'Director','roxwood',{package_id},'QA',101,101,1,0,0,
            md5(random()::text) || md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-ranking")
        .acting_as(&first)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.medic_name", "Z Same")
        .equals("rows.0.position", "Staff")
        .equals("rows.0.transaction_count", 2)
        .equals("rows.0.bonus", 80)
        .equals("rows.1.transaction_count", 1)
        .equals("rows.1.bonus", 40)
        .equals("totals.bonus", 120);
    Ok(())
}
