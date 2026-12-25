use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE identity_duty_audits (
            unit_code text PRIMARY KEY,
            people jsonb NOT NULL,
            checked_at timestamp without time zone NOT NULL,
            checked_by integer REFERENCES user_rh(id) ON DELETE SET NULL
        )",
    )
    .statement()
    .await?;
    Ok(())
}
