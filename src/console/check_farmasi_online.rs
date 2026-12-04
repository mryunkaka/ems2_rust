use laravel::cache;
use laravel::console::{Console, command};
use laravel::prelude::ToSpan;

use crate::pharmacy::online_check;

#[command("farmasi:check-online")]
async fn check_farmasi_online(console: &mut Console) -> laravel::Result<()> {
    let outcome = cache::lock("ems2:farmasi-check-online", 10.minutes())?
        .get(online_check::run)
        .await;
    match outcome {
        Ok(Some(mut report)) => {
            match super::cleanup_farmasi::run_cleanup().await {
                Ok(Some(cleanup)) => {
                    report.activities_cleaned = cleanup.activities_deleted;
                    report.quiz_questions_cleaned = cleanup.quiz_questions_deleted;
                }
                Ok(None) => report.cleanup_skipped = true,
                Err(_) => {
                    report.cleanup_failed = true;
                    tracing::error!("Farmasi cleanup failed; details redacted.");
                }
            }
            console.line(format!(
                "Farmasi check-online: max_duty_offline={}, idle_warnings={}, deadline_offline={}, sessions_closed={}, notifications_deleted={}, pushes_sent={}, pushes_failed={}, pushes_skipped={}, activities_cleaned={}, quiz_questions_cleaned={}, cleanup_skipped={}, cleanup_failed={}",
                report.max_duty_offline,
                report.idle_warnings,
                report.deadline_offline,
                report.sessions_closed,
                report.notifications_deleted,
                report.pushes_sent,
                report.pushes_failed,
                report.pushes_skipped,
                report.activities_cleaned,
                report.quiz_questions_cleaned,
                report.cleanup_skipped,
                report.cleanup_failed,
            ));
        }
        Ok(None) => console.line("Farmasi check-online skipped: another run holds the lock."),
        Err(_) => {
            console.error("Farmasi check-online failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Farmasi check-online failed; details redacted."),
            ));
        }
    }
    Ok(())
}
