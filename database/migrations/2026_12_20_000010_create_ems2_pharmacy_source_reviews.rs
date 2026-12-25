use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_pharmacy_source_reviews (
        unit_code varchar(20) NOT NULL CHECK (unit_code IN ('roxwood','alta')),
        review_date date NOT NULL,
        source_medic_id integer NOT NULL CHECK (source_medic_id > 0),
        anomaly_score_snapshot integer NOT NULL DEFAULT 0,
        suspicious_tx_count integer NOT NULL DEFAULT 0,
        same_second_batch_count integer NOT NULL DEFAULT 0,
        status text NOT NULL DEFAULT 'pending' CHECK (status IN
          ('pending','clarified','manual_entry_after_service','system_gap','confirmed_violation','cleared')),
        question_prompt text,
        medic_statement text,
        reviewer_notes text,
        reviewed_by integer REFERENCES user_rh(id) ON DELETE SET NULL,
        reviewed_at timestamp,
        created_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
        updated_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (unit_code, review_date, source_medic_id)
    )"#).statement().await?;
    Ok(())
}
