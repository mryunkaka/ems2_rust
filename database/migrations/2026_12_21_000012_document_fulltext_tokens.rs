use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE FUNCTION ems_document_fulltext_tokens(input text) RETURNS text
      LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT AS $$
      SELECT coalesce(string_agg(parts[1], ' ' ORDER BY ord), '')
      FROM regexp_matches(lower(input), '[[:alnum:]]+', 'g') WITH ORDINALITY AS tokens(parts, ord)
      WHERE char_length(parts[1]) >= 3 AND parts[1] <> ALL(ARRAY[
        'about','are','com','for','from','how','that','the','this','was','what','when',
        'where','who','will','with','und','www'
      ])
      $$"#).statement().await?;
    Ok(())
}
