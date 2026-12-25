use laravel::console::{Console, command};

#[command("roxy:recover-queue")]
pub async fn recover_roxy_queue(console: &mut Console) -> laravel::Result<()> {
    let count = crate::jobs::roxy_response::recover_queue().await?;
    let connections = crate::jobs::ai_connection_test::recover_queue().await?;
    let interviews = crate::jobs::interview_questions::recover_queue().await?;
    let medical = crate::jobs::medical_record_validation::recover_queue().await?;
    let training = crate::jobs::training_groups::recover_queue().await?;
    let groups = crate::jobs::training_groups::recover_generation().await?;
    let deferred = crate::jobs::ai_queue::recover_deferred().await?;
    console.info(format!(
        "{count} permintaan Roxy, {connections} uji koneksi, {interviews} persiapan interview, {medical} validasi medis, {training} identitas, {groups} pembuatan kelompok dan {deferred} pekerjaan tertunda dikirim ulang."
    ));
    Ok(())
}
