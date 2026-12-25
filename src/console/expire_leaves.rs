use laravel::console::{Console, command};

use crate::http::handlers::leave_monitoring::expire_leaves;

#[command("leave:expire")]
pub async fn expire_leave_command(console: &mut Console) -> laravel::Result<()> {
    let count = expire_leaves().await?;
    console.info(format!("{count} status cuti kedaluwarsa diperbarui."));
    Ok(())
}
