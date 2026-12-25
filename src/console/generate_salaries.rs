use laravel::console::{Console, command};
use laravel::db;

use crate::actions::salaries;

/// Generate missing payroll periods for every unit with sales.
#[command("salary:generate-weekly")]
async fn generate_weekly(console: &mut Console) -> laravel::Result<()> {
    let units = db::query!(
        r#"SELECT DISTINCT LOWER(COALESCE(unit_code,'roxwood')) AS unit
        FROM sales WHERE created_at < DATE_TRUNC('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
        ORDER BY unit"#
    )
    .select()
    .await?;
    for row in units {
        let unit: String = row.try_get("unit")?;
        let count = salaries::generate_missing_weeks(&unit).await?;
        console.line(format!("Payroll generated for {unit}: {count} periods."));
    }
    Ok(())
}
