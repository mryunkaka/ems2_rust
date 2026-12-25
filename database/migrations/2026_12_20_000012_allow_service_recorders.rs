use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems_service_team_members DROP CONSTRAINT ems_service_team_members_member_role_check")
        .statement().await?;
    tx.query("ALTER TABLE ems_service_team_members ADD CONSTRAINT ems_service_team_members_member_role_check CHECK (member_role IN ('doctor','team','recorder'))")
        .statement().await?;
    Ok(())
}
