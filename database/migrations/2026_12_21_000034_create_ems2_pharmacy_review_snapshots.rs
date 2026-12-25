use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_pharmacy_review_snapshots (
        source_id integer PRIMARY KEY,
        unit_code varchar(20) NOT NULL CHECK (unit_code IN ('roxwood','alta')),
        review_date date NOT NULL,
        source_medic_id integer NOT NULL CHECK (source_medic_id > 0),
        anomaly_score_snapshot integer NOT NULL,
        suspicious_tx_count integer NOT NULL,
        same_second_batch_count integer NOT NULL,
        estimated_loss_amount integer NOT NULL,
        status text NOT NULL,
        question_prompt text,
        medic_statement text,
        reviewer_notes text,
        source_reviewed_by integer,
        reviewed_at timestamp,
        created_at timestamp NOT NULL,
        updated_at timestamp NOT NULL,
        UNIQUE (unit_code, review_date, source_medic_id)
    )"#).statement().await?;
    Ok(())
}
