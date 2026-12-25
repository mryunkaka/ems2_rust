use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_roster_record_memberships
        ADD COLUMN doctor_user_id integer REFERENCES user_rh(id) ON DELETE SET NULL,
        ADD COLUMN operation_type text")
        .statement()
        .await?;
    tx.query("CREATE TABLE ems2_roster_record_assignments (
        source_id integer NOT NULL REFERENCES ems2_roster_record_memberships(source_id) ON DELETE CASCADE,
        user_id integer NOT NULL REFERENCES user_rh(id) ON DELETE CASCADE,
        role text NOT NULL CHECK (role IN ('dpjp', 'assistant')),
        PRIMARY KEY (source_id, user_id, role)
    )")
    .statement()
    .await?;
    tx.query("CREATE INDEX ems2_roster_record_assignments_user ON ems2_roster_record_assignments(user_id)")
        .statement()
        .await?;
    tx.query(r#"CREATE VIEW dashboard_roster_medical_assignments AS
      SELECT r.id AS record_id,r.doctor_id AS user_id,'dpjp'::text AS role,
        r.operasi_type::text AS operation_type,r.doctor_id AS doctor_id
      FROM medical_records r WHERE coalesce(r.visibility_scope,'standard')='standard'
        AND r.source_provider IS DISTINCT FROM 'medical_center' AND r.doctor_id IS NOT NULL
      UNION ALL
      SELECT r.id,a.assistant_user_id,'assistant'::text,r.operasi_type::text,r.doctor_id
      FROM effective_medical_record_assistants a JOIN medical_records r ON r.id=a.medical_record_id
      WHERE coalesce(r.visibility_scope,'standard')='standard' AND r.source_provider IS DISTINCT FROM 'medical_center'
      UNION ALL
      SELECT r.id,a.user_id,a.role,m.operation_type,m.doctor_user_id
      FROM medical_records r JOIN ems2_roster_record_memberships m ON m.record_code=r.record_code
      JOIN ems2_roster_record_assignments a ON a.source_id=m.source_id
      WHERE coalesce(r.visibility_scope,'standard')='standard' AND r.source_provider='medical_center'"#)
        .statement()
        .await?;
    Ok(())
}
