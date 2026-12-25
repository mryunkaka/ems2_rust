use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE document_search_statistics (
      id integer PRIMARY KEY CHECK (id=1),
      source_estimated_rows bigint NOT NULL CHECK (source_estimated_rows>0),
      source_rows bigint NOT NULL CHECK (source_rows>0),
      refreshed_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}
