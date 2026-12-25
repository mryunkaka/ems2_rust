use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE COLLATION IF NOT EXISTS ems2_pharmacy_ai_ci (provider = icu, locale = 'und-u-ks-level1', deterministic = false)")
        .statement().await?;
    Ok(())
}
