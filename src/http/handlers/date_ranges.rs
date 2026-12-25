use laravel::db;
use laravel::prelude::OrAbort;

pub(super) async fn calendar_period(
    range: &str,
    from: Option<&str>,
    to: Option<&str>,
) -> laravel::Result<(String, String)> {
    let dates = db::query!(
        r#"WITH clock AS (
        SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today,
               date_trunc('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS monday
    ), period AS (
        SELECT CASE {range}
            WHEN 'today' THEN today WHEN 'yesterday' THEN today - 1 WHEN 'last7' THEN today - 6
            WHEN 'week1' THEN monday - 21 WHEN 'week2' THEN monday - 14 WHEN 'week3' THEN monday - 7
            WHEN 'month1' THEN date_trunc('month', today)::date
            WHEN 'custom' THEN {from}::date ELSE monday END AS start,
          CASE {range}
            WHEN 'today' THEN today WHEN 'yesterday' THEN today - 1 WHEN 'last7' THEN today
            WHEN 'week1' THEN monday - 15 WHEN 'week2' THEN monday - 8 WHEN 'week3' THEN monday - 1
            WHEN 'month1' THEN (date_trunc('month', today) + INTERVAL '1 month - 1 day')::date
            WHEN 'custom' THEN {to}::date ELSE monday + 6 END AS finish FROM clock
    ) SELECT start::text AS start, finish::text AS finish FROM period"#
    )
    .select_one()
    .await?
    .or_abort(422)?;
    Ok((dates.try_get("start")?, dates.try_get("finish")?))
}
