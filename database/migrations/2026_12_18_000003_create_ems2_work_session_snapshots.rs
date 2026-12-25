use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_work_session_snapshots (
        source_id integer PRIMARY KEY,
        source_user_id integer NOT NULL,
        local_user_id integer REFERENCES user_rh(id) ON DELETE SET NULL,
        unit_code text NOT NULL,
        medic_name text NOT NULL,
        medic_jabatan text,
        session_start timestamp NOT NULL,
        session_end timestamp,
        duration_seconds bigint,
        end_reason text,
        source_ended_by_user_id integer,
        session_number integer,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX ems2_work_sessions_unit_start ON ems2_work_session_snapshots (unit_code, session_start)")
        .statement().await?;
    tx.query("CREATE INDEX ems2_work_sessions_user_start ON ems2_work_session_snapshots (local_user_id, session_start)")
        .statement().await?;
    Ok(())
}
