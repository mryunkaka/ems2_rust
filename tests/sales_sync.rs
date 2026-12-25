use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn sales_sync_uses_source_ids_and_excludes_legacy_copies_and_synced_rows(
    app: Application,
) -> laravel::Result<()> {
    db::query!("INSERT INTO api_tokens (token,client_id,is_active) VALUES ('qa-source-token','qa-source-client',1)")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO ems2_pharmacy_audit_sales
         (source_id,tx_hash,unit_code,source_medic_id,medic_name,consumer_name,package_name,price,created_at,synced_to_sheet)
         VALUES (42,'source-pending','roxwood',17,'Medic','QA','Package',100,CURRENT_TIMESTAMP,0),
                (43,'source-synced','roxwood',17,'Medic','QA','Package',100,CURRENT_TIMESTAMP,1)"
    ).statement().await?;
    let package_id: i32 = db::query!("INSERT INTO packages (name,price) VALUES ('QA Source',100) RETURNING id")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,package_id,package_name,price,tx_hash,audit_origin)
         VALUES ('QA','Medic','Staff',{package_id},'Package',100,'source-pending','legacy'),
                ('QA','Medic','Staff',{package_id},'Package',100,'new-rust','rust')"
    )
    .statement()
    .await?;
    let response = app
        .get("/api/sync_sales.php")
        .header("authorization", "Bearer qa-source-token")
        .header("x-client-id", "qa-source-client")
        .await;
    response.assert_ok();
    let sales: Vec<serde_json::Value> = serde_json::from_str(&response.text())?;
    assert_eq!(sales.len(), 2);
    assert_eq!(sales[0]["id"], 42);
    assert_eq!(sales[0]["medic_user_id"], 17);
    assert!(sales[1]["id"].as_i64().unwrap() >= 2147483648);
    assert_eq!(sales[1]["tx_hash"], "new-rust");
    let repeated = app
        .get("/api/sync_sales.php")
        .header("authorization", "Bearer qa-source-token")
        .header("x-client-id", "qa-source-client")
        .await;
    assert_eq!(response.text(), repeated.text());
    Ok(())
}

#[laravel::test]
async fn sales_sync_returns_legacy_hash_without_postgres_char_padding(app: Application) -> laravel::Result<()> {
    db::query!("INSERT INTO api_tokens (token,client_id,is_active) VALUES ('qa-short-token','qa-short-client',1)")
        .statement()
        .await?;
    let package_id: i32 = db::query!("INSERT INTO packages (name,price) VALUES ('QA Legacy',100) RETURNING id")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,package_id,package_name,price,tx_hash)
         VALUES ('QA','Medic','Staff',{package_id},'QA Legacy',100,'legacy-short-hash')"
    )
    .statement()
    .await?;
    let response = app
        .get("/api/sync_sales.php")
        .header("authorization", "Bearer qa-short-token")
        .header("x-client-id", "qa-short-client")
        .await;
    response.assert_ok();
    let sales: Vec<serde_json::Value> = serde_json::from_str(&response.text())?;
    assert_eq!(sales[0]["tx_hash"], "legacy-short-hash");
    Ok(())
}

#[laravel::test]
async fn sales_sync_requires_active_client_and_only_returns_pending_sales(app: Application) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO api_tokens (token,client_id,is_active) VALUES
         ('qa-sync-token','qa-client',1),('qa-disabled-token','qa-client-disabled',0)"
    )
    .statement()
    .await?;
    let package = db::query!("INSERT INTO packages (name,price) VALUES ('QA Package',100) RETURNING id")
        .select_one()
        .await?
        .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,package_id,package_name,price,tx_hash,synced_to_sheet)
         VALUES ('QA','Medic','Staff',{package_id},'QA Package',100,md5('pending')||md5('pending'),0),
                ('QA','Medic','Staff',{package_id},'QA Package',100,md5('synced')||md5('synced'),1)"
    )
    .statement()
    .await?;
    let path = "/api/sync_sales.php";
    app.get(path).await.assert_status(401);
    app.get(path)
        .header("authorization", "Bearer qa-sync-token")
        .await
        .assert_status(401);
    app.get(path)
        .header("authorization", "Bearer qa-sync-token")
        .header("x-client-id", "wrong")
        .await
        .assert_status(403);
    app.get(path)
        .header("authorization", "Bearer qa-disabled-token")
        .header("x-client-id", "qa-client-disabled")
        .await
        .assert_status(403);
    let response = app
        .get(path)
        .header("authorization", "Bearer qa-sync-token")
        .header("x-client-id", "qa-client")
        .await;
    response.assert_ok();
    let sales: Vec<serde_json::Value> = serde_json::from_str(&response.text())?;
    assert_eq!(sales.len(), 1);
    assert_eq!(sales[0]["package_name"], "QA Package");
    assert_eq!(sales[0]["price"], 100);
    Ok(())
}

#[laravel::test]
async fn sales_sync_preserves_source_fields_order_and_batch_limit(app: Application) -> laravel::Result<()> {
    db::query!("INSERT INTO api_tokens (token,client_id,is_active) VALUES ('qa-batch-token','qa-batch-client',1)")
        .statement()
        .await?;
    let package_id: i32 = db::query!("INSERT INTO packages (name,price) VALUES ('QA Batch',200) RETURNING id")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,package_id,package_name,price,
         qty_bandage,qty_ifaks,qty_painkiller,created_at,tx_hash,synced_to_sheet)
         SELECT 'QA','Medic','Staff',{package_id},'QA Batch',200,3,2,1,
         TIMESTAMP '2026-04-28 10:30:00',md5(n::text)||md5(n::text),0 FROM generate_series(1,105) n"
    )
    .statement()
    .await?;
    let response = app
        .get("/api/sync_sales.php")
        .header("authorization", "Bearer qa-batch-token")
        .header("x-client-id", "qa-batch-client")
        .await;
    response.assert_ok();
    let sales: Vec<serde_json::Value> = serde_json::from_str(&response.text())?;
    assert_eq!(sales.len(), 100);
    assert_eq!(sales[0].as_object().unwrap().len(), 10);
    assert_eq!(sales[0]["medic_user_id"], serde_json::Value::Null);
    assert_eq!(sales[0]["medic_name"], "Medic");
    assert_eq!(sales[0]["package_name"], "QA Batch");
    assert_eq!(sales[0]["price"], 200);
    assert_eq!(sales[0]["qty_bandage"], 3);
    assert_eq!(sales[0]["qty_ifaks"], 2);
    assert_eq!(sales[0]["qty_painkiller"], 1);
    assert_eq!(sales[0]["created_at"], "2026-04-28 10:30:00");
    assert_eq!(sales[0]["tx_hash"].as_str().unwrap().trim().len(), 64);
    assert!(
        sales
            .windows(2)
            .all(|pair| pair[0]["id"].as_i64() < pair[1]["id"].as_i64())
    );
    let pending: i64 = db::query!("SELECT count(*) AS n FROM sales WHERE synced_to_sheet=0")
        .select_one()
        .await?
        .unwrap()
        .try_get("n")?;
    assert_eq!(pending, 105);
    Ok(())
}
