use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE candidate_source_exports (
        applicant_id integer PRIMARY KEY REFERENCES medical_applicants(id) ON DELETE CASCADE,
        status_label text NOT NULL,
        ai_decision_label text NOT NULL,
        outcome_and_interviewer text NOT NULL,
        is_current boolean NOT NULL DEFAULT true,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"CREATE FUNCTION invalidate_candidate_source_export() RETURNS trigger
        LANGUAGE plpgsql AS $$
        DECLARE candidate_id integer;
        BEGIN
            IF TG_TABLE_NAME = 'medical_applicants' THEN
                candidate_id := NEW.id;
                IF OLD.status IS NOT DISTINCT FROM NEW.status THEN RETURN NULL; END IF;
            ELSIF TG_OP = 'DELETE' THEN
                candidate_id := OLD.applicant_id;
            ELSE
                candidate_id := NEW.applicant_id;
            END IF;
            UPDATE candidate_source_exports SET is_current=false
            WHERE applicant_id=candidate_id AND is_current;
            RETURN NULL;
        END $$"#).statement().await?;
    tx.query("CREATE TRIGGER candidate_source_status_changed AFTER UPDATE OF status ON medical_applicants FOR EACH ROW EXECUTE FUNCTION invalidate_candidate_source_export()")
        .statement().await?;
    for statement in [
        "CREATE TRIGGER candidate_source_changed AFTER INSERT OR UPDATE OR DELETE ON ai_test_results FOR EACH ROW EXECUTE FUNCTION invalidate_candidate_source_export()",
        "CREATE TRIGGER candidate_source_changed AFTER INSERT OR UPDATE OR DELETE ON applicant_interview_results FOR EACH ROW EXECUTE FUNCTION invalidate_candidate_source_export()",
        "CREATE TRIGGER candidate_source_changed AFTER INSERT OR UPDATE OR DELETE ON applicant_interview_scores FOR EACH ROW EXECUTE FUNCTION invalidate_candidate_source_export()",
        "CREATE TRIGGER candidate_source_changed AFTER INSERT OR UPDATE OR DELETE ON applicant_final_decisions FOR EACH ROW EXECUTE FUNCTION invalidate_candidate_source_export()",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
