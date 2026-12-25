use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE web_push_outbox ALTER COLUMN inbox_id DROP NOT NULL")
        .statement().await?;
    tx.query(r#"ALTER TABLE web_push_outbox ADD COLUMN pharmacy_notification_id integer
        REFERENCES user_farmasi_notifications(id) ON DELETE CASCADE,
        ADD CONSTRAINT web_push_outbox_one_source CHECK (
          (inbox_id IS NOT NULL AND pharmacy_notification_id IS NULL) OR
          (inbox_id IS NULL AND pharmacy_notification_id IS NOT NULL)
        ),
        ADD UNIQUE (pharmacy_notification_id, subscription_id)"#).statement().await?;
    tx.query(r#"CREATE FUNCTION enqueue_pharmacy_warning_push() RETURNS trigger LANGUAGE plpgsql AS $$
      BEGIN
        IF NEW.type='check_online' AND NEW.is_read=0 THEN
          INSERT INTO web_push_outbox (pharmacy_notification_id, subscription_id)
          SELECT NEW.id, id FROM user_push_subscriptions
          WHERE user_id=NEW.user_id AND app_origin='ems2-rust';
        END IF;
        RETURN NEW;
      END; $$"#).statement().await?;
    tx.query(r#"CREATE TRIGGER enqueue_pharmacy_warning_push AFTER INSERT ON user_farmasi_notifications
        FOR EACH ROW EXECUTE FUNCTION enqueue_pharmacy_warning_push()"#).statement().await?;
    Ok(())
}
