use laravel::console::{Console, command};

#[command("medical-records:queue-validation")]
pub async fn queue_medical_record_validation(console: &mut Console) -> laravel::Result<()> {
    let count = crate::actions::medical_record_validation::enqueue_validation(None, None).await?;
    console.info(&format!("{count} pemeriksaan rekam medis masuk antrean."));
    Ok(())
}
