use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_interview_history_snapshots (
        applicant_id integer NOT NULL REFERENCES medical_applicants(id) ON DELETE CASCADE,
        reviewer_id integer NOT NULL REFERENCES user_rh(id) ON DELETE CASCADE,
        applicant_fingerprint text NOT NULL,
        reviewer_fingerprint text NOT NULL,
        source_data jsonb NOT NULL,
        is_current boolean NOT NULL DEFAULT true,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (applicant_id, reviewer_id)
    )"#).statement().await?;
    Ok(())
}
