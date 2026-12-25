use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE document_folders ADD CONSTRAINT document_folders_parent_fk FOREIGN KEY (parent_id) REFERENCES document_folders(id) ON DELETE RESTRICT")
        .statement().await?;
    tx.query("ALTER TABLE document_files ADD CONSTRAINT document_files_folder_fk FOREIGN KEY (folder_id) REFERENCES document_folders(id) ON DELETE RESTRICT")
        .statement().await?;
    Ok(())
}
