use laravel::console::{Console, command};

#[command("birthdays:send-evening")]
pub async fn send_birthday_messages(console: &mut Console) -> laravel::Result<()> {
    let count = crate::jobs::birthday_messages::dispatch_evening().await?;
    console.info(format!("{count} ucapan ulang tahun masuk antrean."));
    Ok(())
}
