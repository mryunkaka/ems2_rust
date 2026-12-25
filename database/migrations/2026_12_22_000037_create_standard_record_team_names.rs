use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE VIEW ems2_standard_record_team_names AS
      SELECT r.id AS medical_record_id, t.person->>'role' AS team_role,
             lower(btrim(t.person->>'citizen_id')) AS citizen_id,
             min(btrim(t.person->>'name')) AS full_name
      FROM medical_records r
      LEFT JOIN user_rh d ON d.id=r.doctor_id
      LEFT JOIN user_rh c ON c.id=r.created_by
      JOIN medical_record_source_snapshots s ON s.record_code=r.record_code
        AND NOT s.identity_conflict
        AND lower(s.unit_code)=lower(coalesce(d.unit_code,c.unit_code,'roxwood'))
        AND s.data->'cells'->>2=r.patient_name
        AND coalesce(nullif(nullif(nullif(btrim(r.patient_citizen_id),'-'),'—'),''),'') =
            coalesce(nullif(nullif(nullif(btrim(s.data->'cells'->>4),'-'),'—'),''),'')
      JOIN LATERAL jsonb_array_elements(
        CASE WHEN jsonb_typeof(s.data->'team')='array' THEN s.data->'team' ELSE '[]'::jsonb END
      ) t(person) ON true
      WHERE coalesce(r.visibility_scope,'standard')='standard'
        AND t.person->>'role' IN ('Asisten Operasi','Diinput Oleh')
        AND nullif(btrim(t.person->>'citizen_id'),'') IS NOT NULL
        AND btrim(t.person->>'citizen_id') NOT IN ('-','—')
        AND nullif(btrim(t.person->>'name'),'') IS NOT NULL
        AND btrim(t.person->>'name') NOT IN ('-','—')
      GROUP BY r.id,t.person->>'role',lower(btrim(t.person->>'citizen_id'))
      HAVING count(*)=1"#).statement().await?;
    Ok(())
}
