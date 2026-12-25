use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE FUNCTION ems2_roster_profile_fingerprint(u user_rh) RETURNS text
      LANGUAGE sql IMMUTABLE AS $$
      SELECT md5(jsonb_build_array(u.full_name,u.citizen_id,u.unit_code,u.position,u.is_active,
        u.resigned_at,u.resigned_by,u.resign_reason,u.reactivated_at,u.reactivated_by,u.reactivated_note,
        u.cuti_start_date,u.cuti_end_date,u.cuti_days_total,u.cuti_original_days,u.cuti_status,
        u.cuti_approved_by,u.cuti_approved_at,u.cuti_ended_at,u.cuti_ended_by)::text)
      $$"#).statement().await?;
    tx.query("CREATE TABLE ems2_roster_historical_members (
      local_id integer PRIMARY KEY REFERENCES user_rh(id) ON DELETE CASCADE,
      source_id integer NOT NULL UNIQUE,
      profile_fingerprint text NOT NULL,
      dump_sha256 text NOT NULL,
      captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )").statement().await?;
    Ok(())
}
