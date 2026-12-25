use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE OR REPLACE VIEW ems2_standard_record_physician_names AS
      SELECT r.id AS medical_record_id, min(btrim(t.person->>'name')) AS physician_name
      FROM medical_records r
      LEFT JOIN user_rh d ON d.id=r.doctor_id
      LEFT JOIN user_rh c ON c.id=r.created_by
      JOIN medical_record_source_snapshots s ON s.record_code=r.record_code
        AND NOT s.identity_conflict
        AND lower(s.unit_code)=lower(coalesce(d.unit_code,c.unit_code,'roxwood'))
        AND s.data->'cells'->>2=r.patient_name
        AND coalesce(nullif(nullif(nullif(btrim(r.patient_citizen_id),'-'),'—'),''),'') =
            coalesce(nullif(nullif(nullif(btrim(s.data->'cells'->>4),'-'),'—'),''),'')
      JOIN LATERAL jsonb_array_elements(coalesce(s.data->'team','[]'::jsonb)) t(person)
        ON t.person->>'role'='Dokter DPJP'
      WHERE coalesce(r.visibility_scope,'standard')='standard'
        AND (r.source_provider='medical_center' OR
          (nullif(btrim(d.citizen_id),'') IS NOT NULL
           AND lower(btrim(t.person->>'citizen_id'))=lower(btrim(d.citizen_id))))
      GROUP BY r.id
      HAVING count(*)=1 AND nullif(btrim(min(t.person->>'name')),'') IS NOT NULL
        AND btrim(min(t.person->>'name')) NOT IN ('-','—')"#)
        .statement().await?;
    Ok(())
}
