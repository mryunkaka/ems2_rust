use laravel::console::{Console, command};

use crate::actions::weekly_salary;

#[command("salary:generate-weekly")]
async fn generate_weekly_salary(console: &mut Console) -> laravel::Result<()> {
    match weekly_salary::run().await {
        Ok(Some(report)) => console.line(format!(
            "Salary backfill: periods_created={}, periods_skipped_existing={}, periods_without_sales={}, salary_rows_created={}",
            report.periods_created,
            report.periods_skipped_existing,
            report.periods_without_sales,
            report.salary_rows_created,
        )),
        Ok(None) => console.line("Salary backfill skipped: another run holds the lock."),
        Err(_) => {
            console.error("Salary backfill failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Salary backfill failed; details redacted."),
            ));
        }
    }
    Ok(())
}
