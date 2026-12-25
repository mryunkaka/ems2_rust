use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE specialist_assessment_source_snapshots (
        assessment_code text PRIMARY KEY,
        source_id bigint NOT NULL UNIQUE,
        unit_code text NOT NULL,
        request_id bigint NOT NULL,
        user_name text NOT NULL,
        citizen_id text,
        from_position text NOT NULL,
        to_position text NOT NULL,
        assessor text NOT NULL,
        clinical integer NOT NULL,
        training integer NOT NULL,
        readiness integer NOT NULL,
        total integer NOT NULL,
        recommendation text NOT NULL,
        notes text,
        assessed_at timestamp without time zone NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"CREATE TABLE specialist_authorization_source_snapshots (
        authorization_code text PRIMARY KEY,
        source_id bigint NOT NULL UNIQUE,
        unit_code text NOT NULL,
        user_name text NOT NULL,
        specialty text NOT NULL,
        scope text NOT NULL,
        effective date NOT NULL,
        expiry date,
        status text NOT NULL,
        assessment_code text,
        approver text,
        notes text,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX specialist_assessment_snapshot_unit ON specialist_assessment_source_snapshots (unit_code, assessed_at DESC)")
        .statement().await?;
    tx.query("CREATE INDEX specialist_authorization_snapshot_unit ON specialist_authorization_source_snapshots (unit_code, effective DESC)")
        .statement().await?;
    tx.query("ALTER TABLE specialist_authorizations ADD COLUMN source_assessment_code text")
        .statement().await?;
    Ok(())
}
