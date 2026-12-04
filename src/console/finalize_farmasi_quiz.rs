use laravel::console::{Console, command};

#[command("farmasi:quiz-finalize-weekly")]
async fn finalize_farmasi_quiz(console: &mut Console) -> laravel::Result<()> {
    match crate::pharmacy::quiz::finalize_expired_weeks().await {
        Ok(()) => console.line("Farmasi quiz weekly finalization checked."),
        Err(_) => {
            console.error("Farmasi quiz weekly finalization failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Farmasi quiz weekly finalization failed; details redacted."),
            ));
        }
    }
    Ok(())
}
