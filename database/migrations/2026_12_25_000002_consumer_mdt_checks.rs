use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE consumer_mdt_checks (
        unit_code text NOT NULL, citizen_id varchar(20) NOT NULL,
        result text NOT NULL CHECK (result IN ('empty','verified','retry')),
        checked_by integer NOT NULL, checked_at timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY(unit_code,citizen_id)
    )").statement().await?;
    Ok(())
}
