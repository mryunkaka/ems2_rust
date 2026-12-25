use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_salary_snapshots (
      source_id integer PRIMARY KEY,
      source_medic_id integer, medic_user_id integer REFERENCES user_rh(id) ON DELETE SET NULL,
      medic_name text NOT NULL, medic_jabatan text,
      period_start date NOT NULL, period_end date NOT NULL,
      total_transaksi integer NOT NULL, total_item integer NOT NULL,
      total_rupiah integer NOT NULL, bonus_40 integer NOT NULL,
      status text NOT NULL, paid_by text, paid_at timestamp, unit_code text,
      captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX ems2_salary_snapshots_unit_period ON ems2_salary_snapshots(unit_code,period_end,medic_user_id)")
        .statement().await?;
    Ok(())
}
