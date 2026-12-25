use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE salary_archive_evidence (
        salary_id integer PRIMARY KEY REFERENCES salary(id) ON DELETE CASCADE,
        source_id integer NOT NULL UNIQUE,
        dump_sha256 text NOT NULL CHECK (length(dump_sha256) = 64),
        medic_name text NOT NULL,
        unit_code text,
        period_start date NOT NULL,
        period_end date NOT NULL,
        amount integer NOT NULL,
        paid_by text NOT NULL,
        paid_at timestamp NOT NULL,
        verified_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}
