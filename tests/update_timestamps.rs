use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn updates_preserve_explicit_timestamps_and_ignore_unchanged_rows(_app: Application) -> laravel::Result<()> {
    let row = db::query!(
        "INSERT INTO document_folders (unit_code,division,name,updated_at) \
         VALUES ('roxwood','QA','Timestamp QA',TIMESTAMP '2001-01-01 00:00:00') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let id: i32 = row.try_get("id")?;

    let row = db::query!(
        "UPDATE document_folders SET name='Changed QA' WHERE id={id} \
         RETURNING updated_at > TIMESTAMP '2001-01-01 00:00:00' AS touched"
    )
    .select_one()
    .await?
    .unwrap();
    assert!(row.try_get::<bool>("touched")?);

    let row = db::query!(
        "UPDATE document_folders SET name='Restored QA',updated_at=TIMESTAMP '2002-01-01 00:00:00' \
         WHERE id={id} RETURNING updated_at = TIMESTAMP '2002-01-01 00:00:00' AS preserved"
    )
    .select_one()
    .await?
    .unwrap();
    assert!(row.try_get::<bool>("preserved")?);

    let row = db::query!(
        "UPDATE document_folders SET name=name WHERE id={id} \
         RETURNING updated_at = TIMESTAMP '2002-01-01 00:00:00' AS unchanged"
    )
    .select_one()
    .await?
    .unwrap();
    assert!(row.try_get::<bool>("unchanged")?);
    Ok(())
}
