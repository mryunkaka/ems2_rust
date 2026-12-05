use laravel::console::{Console, command};
use std::time::Duration;

use crate::actions::ai_queue_worker;

#[command("ai-queue:work")]
async fn work_ai_queue(console: &mut Console) -> laravel::Result<()> {
    match ai_queue_worker::run_batch(Duration::from_secs(50)).await {
        Ok(processed) => console.line(format!("AI queue: {processed} provider test jobs processed.")),
        Err(_) => {
            console.error("AI queue worker failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("AI queue worker failed; details redacted."),
            ));
        }
    }
    Ok(())
}
