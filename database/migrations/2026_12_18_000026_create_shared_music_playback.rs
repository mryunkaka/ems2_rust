use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"CREATE TABLE shared_music_playback (
        id smallint PRIMARY KEY CHECK (id=1),
        track_id bigint REFERENCES shared_music_queue(id) ON DELETE SET NULL,
        started_at timestamptz
    )"#,
    )
    .statement()
    .await?;
    tx.query("INSERT INTO shared_music_playback (id) VALUES (1)")
        .statement()
        .await?;
    Ok(())
}
