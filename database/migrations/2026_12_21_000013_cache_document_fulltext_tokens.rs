use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE document_files ADD COLUMN fulltext_tokens text
      GENERATED ALWAYS AS (ems_document_fulltext_tokens(
        coalesce(title,'') || ' ' || coalesce(tags,'') || ' ' || coalesce(extracted_text,''))) STORED"#)
        .statement().await?;
    Ok(())
}
