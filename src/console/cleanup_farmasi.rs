use laravel::cache;
use laravel::console::{Console, command};
use laravel::db;
use laravel::prelude::ToSpan;

#[derive(Default)]
pub(crate) struct CleanupReport {
    pub(crate) activities_deleted: u64,
    pub(crate) quiz_questions_deleted: u64,
}

/// Remove old pharmacy activity and completed quiz question rows.
#[command("farmasi:cleanup")]
async fn cleanup_farmasi(console: &mut Console) -> laravel::Result<()> {
    let outcome = run_cleanup().await;
    match outcome {
        Ok(Some(report)) => console.line(format!(
            "Farmasi cleanup: activities_deleted={}, quiz_questions_deleted={}",
            report.activities_deleted, report.quiz_questions_deleted
        )),
        Ok(None) => console.line("Farmasi cleanup skipped: another run holds the lock."),
        Err(_) => {
            console.error("Farmasi cleanup failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Farmasi cleanup failed; details redacted."),
            ));
        }
    }
    Ok(())
}

pub(crate) async fn run_cleanup() -> laravel::Result<Option<CleanupReport>> {
    cache::lock("ems2:farmasi-cleanup", 2.hours())?
        .get(async || cleanup_tables().await)
        .await
}

async fn cleanup_tables() -> laravel::Result<CleanupReport> {
    db::default_connection()?
        .transaction(async |tx| {
            let mut report = CleanupReport::default();
            if table_exists(tx, "farmasi_activities").await? {
                report.activities_deleted = db::query!(
                    tx,
                    "DELETE FROM farmasi_activities WHERE created_at < DATE_SUB(NOW(), INTERVAL 14 DAY)"
                )
                .delete()
                .await?;
            }

            if table_exists(tx, "farmasi_quiz_session_questions").await?
                && table_exists(tx, "farmasi_quiz_sessions").await?
            {
                report.quiz_questions_deleted = db::query!(
                    tx,
                    "DELETE sq FROM farmasi_quiz_session_questions sq INNER JOIN farmasi_quiz_sessions s ON s.id = sq.session_id WHERE s.completed_at IS NOT NULL AND s.pass_status IN ('passed', 'failed')"
                )
                .delete()
                .await?;
            }
            Ok(report)
        })
        .await
}

async fn table_exists(tx: &mut laravel::db::AnyTransaction<'_>, table: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!(
        tx,
        "SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}
