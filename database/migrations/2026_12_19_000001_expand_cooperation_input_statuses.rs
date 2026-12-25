use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE general_affair_cooperation_inputs DROP CONSTRAINT general_affair_cooperation_inputs_status_check")
        .statement()
        .await?;
    tx.query("ALTER TABLE general_affair_cooperation_inputs ADD CONSTRAINT general_affair_cooperation_inputs_status_check CHECK (status IN ('pending','review','active','paid','archived'))")
        .statement()
        .await?;
    Ok(())
}
