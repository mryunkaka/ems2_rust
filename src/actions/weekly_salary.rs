use laravel::cache;
use laravel::db::{self, AnyTransaction};
use laravel::prelude::ToSpan;

#[derive(Default)]
pub(crate) struct BackfillReport {
    pub(crate) periods_created: u64,
    pub(crate) periods_skipped_existing: u64,
    pub(crate) periods_without_sales: u64,
    pub(crate) salary_rows_created: u64,
}

#[derive(laravel::db::FromRow)]
struct WeekPeriod {
    period_start: String,
}

#[derive(laravel::db::FromRow)]
struct SalaryAggregate {
    medic_user_id: Option<i64>,
    medic_name: String,
    medic_jabatan: Option<String>,
    total_transaksi: i64,
    total_item: i64,
    total_rupiah: i64,
}

pub(crate) async fn run() -> laravel::Result<Option<BackfillReport>> {
    cache::lock("ems2:salary-generate-weekly", 24.hours())?
        .get(|| backfill(None))
        .await
}

pub(crate) async fn run_for_unit(unit: &str) -> laravel::Result<Option<BackfillReport>> {
    if !matches!(unit, "roxwood" | "alta") {
        return Err(laravel::Error::new(
            422,
            std::io::Error::other("unsupported salary unit"),
        ));
    }
    cache::lock("ems2:salary-generate-weekly", 24.hours())?
        .get(|| backfill(Some(unit)))
        .await
}

async fn backfill(selected_unit: Option<&str>) -> laravel::Result<BackfillReport> {
    let sales_has_unit_code = column_exists("sales", "unit_code").await?;
    let salary_has_unit_code = column_exists("salary", "unit_code").await?;
    if salary_has_unit_code && !salary_unique_includes_unit().await? {
        return Err(laravel::Error::new(
            500,
            std::io::Error::other("salary unique key does not include unit_code; weekly salary backfill stopped"),
        ));
    }

    let units = match selected_unit {
        Some(unit) => vec![unit],
        None if sales_has_unit_code => vec!["roxwood", "alta"],
        None => vec!["roxwood"],
    };
    let mut report = BackfillReport::default();

    for unit in units {
        let periods = load_periods(sales_has_unit_code, unit).await?;
        for period in periods {
            let period_end = period_end(&period.period_start).await?;
            match create_period(
                &period.period_start,
                &period_end,
                unit,
                sales_has_unit_code,
                salary_has_unit_code,
            )
            .await?
            {
                PeriodResult::Created(rows) => {
                    report.periods_created += 1;
                    report.salary_rows_created += rows;
                }
                PeriodResult::AlreadyExists => report.periods_skipped_existing += 1,
                PeriodResult::NoSales => report.periods_without_sales += 1,
            }
        }
    }

    Ok(report)
}

enum PeriodResult {
    Created(u64),
    AlreadyExists,
    NoSales,
}

async fn load_periods(sales_has_unit_code: bool, unit: &str) -> laravel::Result<Vec<WeekPeriod>> {
    let periods = if sales_has_unit_code {
        db::query!(
            "SELECT DATE_FORMAT(DATE_SUB(DATE(created_at), INTERVAL WEEKDAY(created_at) DAY), '%Y-%m-%d') AS period_start FROM sales WHERE (unit_code = {unit} OR ({unit} = 'roxwood' AND unit_code IS NULL)) AND DATE_ADD(DATE_SUB(DATE(created_at), INTERVAL WEEKDAY(created_at) DAY), INTERVAL 6 DAY) < NOW() GROUP BY period_start ORDER BY period_start"
        )
        .select_as::<WeekPeriod>()
        .await?
    } else {
        db::query!(
            "SELECT DATE_FORMAT(DATE_SUB(DATE(created_at), INTERVAL WEEKDAY(created_at) DAY), '%Y-%m-%d') AS period_start FROM sales WHERE DATE_ADD(DATE_SUB(DATE(created_at), INTERVAL WEEKDAY(created_at) DAY), INTERVAL 6 DAY) < NOW() GROUP BY period_start ORDER BY period_start"
        )
            .select_as::<WeekPeriod>()
            .await?
    };
    Ok(periods)
}

async fn period_end(period_start: &str) -> laravel::Result<String> {
    db::query!("SELECT DATE_FORMAT(DATE_ADD({period_start}, INTERVAL 6 DAY), '%Y-%m-%d')")
        .scalar()
        .await?
        .ok_or_else(|| laravel::Error::new(500, std::io::Error::other("salary period end missing")))
}

async fn create_period(
    period_start: &str,
    period_end: &str,
    unit: &str,
    sales_has_unit_code: bool,
    salary_has_unit_code: bool,
) -> laravel::Result<PeriodResult> {
    db::default_connection()?
        .transaction(async |tx| {
            let existing: i64 = if salary_has_unit_code {
                db::query!(
                    tx,
                    "SELECT COUNT(*) FROM salary WHERE period_start = {period_start} AND period_end = {period_end} AND (unit_code = {unit} OR ({unit} = 'roxwood' AND unit_code IS NULL))"
                )
                .scalar()
                .await?
                .unwrap_or_default()
            } else {
                db::query!(
                    tx,
                    "SELECT COUNT(*) FROM salary WHERE period_start = {period_start} AND period_end = {period_end}"
                )
                .scalar()
                .await?
                .unwrap_or_default()
            };
            if existing > 0 {
                return Ok(PeriodResult::AlreadyExists);
            }

            let rows = load_sales_aggregates(tx, period_start, period_end, unit, sales_has_unit_code).await?;
            if rows.is_empty() {
                return Ok(PeriodResult::NoSales);
            }

            let mut inserted = 0_u64;
            for row in rows {
                let bonus_40 = ((row.total_rupiah as f64) * 0.4).floor() as i64;
                if salary_has_unit_code {
                    db::query!(
                        tx,
                        "INSERT INTO salary (medic_user_id, medic_name, medic_jabatan, period_start, period_end, total_transaksi, total_item, total_rupiah, bonus_40, unit_code) VALUES ({row.medic_user_id}, {row.medic_name}, {row.medic_jabatan}, {period_start}, {period_end}, {row.total_transaksi}, {row.total_item}, {row.total_rupiah}, {bonus_40}, {unit})"
                    )
                    .insert()
                    .await?;
                } else {
                    db::query!(
                        tx,
                        "INSERT INTO salary (medic_user_id, medic_name, medic_jabatan, period_start, period_end, total_transaksi, total_item, total_rupiah, bonus_40) VALUES ({row.medic_user_id}, {row.medic_name}, {row.medic_jabatan}, {period_start}, {period_end}, {row.total_transaksi}, {row.total_item}, {row.total_rupiah}, {bonus_40})"
                    )
                    .insert()
                    .await?;
                }
                inserted += 1;
            }

            Ok(PeriodResult::Created(inserted))
        })
        .await
}

async fn load_sales_aggregates(
    tx: &mut AnyTransaction<'_>,
    period_start: &str,
    period_end: &str,
    unit: &str,
    sales_has_unit_code: bool,
) -> laravel::Result<Vec<SalaryAggregate>> {
    let rows = if sales_has_unit_code {
        db::query!(
            tx,
            "SELECT medic_user_id, MAX(medic_name) AS medic_name, MAX(medic_jabatan) AS medic_jabatan, COUNT(*) AS total_transaksi, COALESCE(SUM(qty_bandage + qty_ifaks + qty_painkiller), 0) AS total_item, COALESCE(SUM(price), 0) AS total_rupiah FROM sales WHERE created_at >= {period_start} AND created_at < DATE_ADD({period_end}, INTERVAL 1 DAY) AND (unit_code = {unit} OR ({unit} = 'roxwood' AND unit_code IS NULL)) GROUP BY medic_user_id"
        )
        .select_as::<SalaryAggregate>()
        .await?
    } else {
        db::query!(
            tx,
            "SELECT medic_user_id, MAX(medic_name) AS medic_name, MAX(medic_jabatan) AS medic_jabatan, COUNT(*) AS total_transaksi, COALESCE(SUM(qty_bandage + qty_ifaks + qty_painkiller), 0) AS total_item, COALESCE(SUM(price), 0) AS total_rupiah FROM sales WHERE created_at >= {period_start} AND created_at < DATE_ADD({period_end}, INTERVAL 1 DAY) GROUP BY medic_user_id"
        )
        .select_as::<SalaryAggregate>()
        .await?
    };
    Ok(rows)
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn salary_unique_includes_unit() -> laravel::Result<bool> {
    let count: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'salary' AND INDEX_NAME = 'uniq_salary' AND COLUMN_NAME = 'unit_code'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}
