use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("consumer_name_correction_logs", |table| {
            table.id();
            table.integer("actor_user_id");
            table.string("unit_code").length(20);
            table.string("old_name").length(100);
            table.string("new_name").length(100);
            table.integer("affected_rows").unsigned();
            table.timestamp("created_at").use_current();
            table.index(["unit_code", "created_at"]);
            table.index(["actor_user_id", "created_at"]);
        })
        .await
}
