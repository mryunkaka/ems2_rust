use chrono::Datelike;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::models::UserRh;

#[derive(Serialize)]
struct DashboardData {
    full_name: String,
    unit_code: Option<String>,
    stats: DashboardStats,
    monthly_records: Vec<ChartPoint>,
    records_by_type: Vec<ChartPoint>,
    active_staff_by_unit: Vec<ChartPoint>,
    pharmacy: PharmacySummary,
    duty_ranking: Vec<DutyRank>,
    salary_ranking: Option<SalarySummary>,
    weekly: WeeklySummary,
    pharmacy_winners: Vec<PharmacyWinner>,
    can_choose_unit: bool,
    weekly_unit: String,
}

#[laravel::query]
pub struct DashboardFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

#[derive(Serialize)]
struct PharmacyWinner {
    label: String,
    photo_url: Option<String>,
    medic: Option<String>,
    bonus: f64,
}

#[derive(Serialize)]
struct WeeklySummary {
    range: String,
    start: String,
    end: String,
    pharmacy: Vec<ChartPoint>,
    medical: Vec<ChartPoint>,
    weeks: Vec<WeeklyResult>,
}

#[derive(Serialize)]
struct WeeklyResult {
    photo_url: Option<String>,
    start: String,
    end: String,
    income: i64,
    winner: Option<String>,
    bonus: i64,
}

#[derive(Serialize)]
struct DashboardStats {
    active_staff: i64,
    verified_staff: i64,
    medical_records: i64,
    records_this_month: i64,
    pending_registrations: i64,
    stale_sync: i64,
    review_sync: i64,
}

#[derive(Serialize)]
struct ChartPoint {
    label: String,
    value: i64,
}

#[derive(Serialize)]
struct PharmacySummary {
    last_30_days_total: i64,
    breakdown: Vec<ChartPoint>,
}

#[derive(Serialize)]
struct DutyRank {
    photo_url: Option<String>,
    full_name: String,
    hours: f64,
}

#[derive(Serialize)]
struct SalarySummary {
    start: String,
    end: String,
    estimated: bool,
    ranking: Vec<SalaryRank>,
}

#[derive(Serialize)]
struct SalaryRank {
    photo_url: Option<String>,
    full_name: String,
    amount: i64,
}

#[laravel::auth::page(home)]
pub async fn show(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<DashboardFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let user_id = user.id as i32;
    let trainee = db::query!(
        "SELECT lower(trim(coalesce(position,''))) IN ('trainee','training') AS trainee FROM user_rh WHERE id={user_id}"
    )
    .select_one()
    .await?
    .and_then(|r| r.try_get::<bool>("trainee").ok())
    .unwrap_or(false);
    let (first, last, range) = dashboard_range(&filters).await?;
    if trainee {
        let counts = db::query!(
            r#"SELECT
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%P3K%')::bigint AS p3k,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%BANDAGE%')::bigint AS bandage,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%GAUZE%')::bigint AS gauze,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%IODINE%')::bigint AS iodine,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%SYRINGE%')::bigint AS syringe,
          count(*) FILTER (WHERE operasi_tingkat='plastik')::bigint AS plastik,
          count(*) FILTER (WHERE operasi_tingkat='ringan')::bigint AS ringan,
          count(*) FILTER (WHERE operasi_tingkat='berat')::bigint AS berat
          FROM visible_ems_sales WHERE created_at >= {first}::date AND created_at < {last}::date+1
          AND lower(unit_code)=lower({unit})"#
        )
        .select_one()
        .await?
        .expect("dashboard counts");
        let mut metrics = Vec::new();
        for (key, label) in [
            ("p3k", "Total P3K"),
            ("bandage", "Total Bandage"),
            ("gauze", "Total Gauze"),
            ("iodine", "Total Iodine"),
            ("syringe", "Total Syringe"),
            ("plastik", "Operasi Plastik"),
            ("ringan", "Operasi Ringan"),
            ("berat", "Operasi Berat"),
        ] {
            metrics.push(ChartPoint {
                label: label.into(),
                value: counts.try_get(key)?,
            });
        }
        return Ok(inertia::render(
            "TraineeDashboard",
            props! { metrics, first, last, range, unit },
        ));
    }
    let org_wide = db::query!("SELECT COALESCE(can_view_all_units,0) AS allowed FROM user_rh WHERE id={user_id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get::<i16>("allowed")?
        == 1;
    let totals = db::query!(
        r#"WITH visible_records AS (
            SELECT r.* FROM medical_records r
            LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
            WHERE coalesce(r.visibility_scope,'standard')='standard'
            AND ({org_wide} OR lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit}))
        ), visible_staff AS (
            SELECT * FROM user_rh WHERE {org_wide} OR lower(coalesce(unit_code,'roxwood'))=lower({unit})
        )
        SELECT
            (SELECT COUNT(*)::bigint FROM visible_staff WHERE is_active=1) AS active_staff,
            (SELECT COUNT(*)::bigint FROM visible_staff WHERE is_active=1 AND is_verified=1) AS verified_staff,
            (SELECT COUNT(*)::bigint FROM visible_records) AS medical_records,
            (SELECT COUNT(*)::bigint FROM visible_records WHERE created_at >= date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')) AS records_this_month,
            (SELECT COUNT(*)::bigint FROM visible_staff WHERE is_verified=0) AS pending_registrations,
            (SELECT COUNT(*)::bigint FROM visible_records WHERE remote_sync_state='stale') AS stale_sync,
            (SELECT COUNT(*)::bigint FROM visible_records WHERE remote_sync_state='needs_review') AS review_sync"#
    )
    .select_one().await?.or_abort(500)?;

    let stats = DashboardStats {
        active_staff: totals.try_get("active_staff")?,
        verified_staff: totals.try_get("verified_staff")?,
        medical_records: totals.try_get("medical_records")?,
        records_this_month: totals.try_get("records_this_month")?,
        pending_registrations: totals.try_get("pending_registrations")?,
        stale_sync: totals.try_get("stale_sync")?,
        review_sync: totals.try_get("review_sync")?,
    };

    let monthly_records = db::query!(
        r#"SELECT TO_CHAR(months.month_start, 'Mon') AS label, COUNT(records.id)::bigint AS value
           FROM generate_series(
               date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '5 months',
               date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
               INTERVAL '1 month'
           ) AS months(month_start)
           LEFT JOIN (
             SELECT r.* FROM medical_records r
             LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
             WHERE coalesce(r.visibility_scope,'standard')='standard'
               AND ({org_wide} OR lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit}))
           ) AS records ON date_trunc('month', records.created_at)=months.month_start
           GROUP BY months.month_start
           ORDER BY months.month_start"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(ChartPoint {
            label: row.try_get("label")?,
            value: row.try_get("value")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let records_by_type = db::query!(
        r#"SELECT CASE operasi_type
               WHEN 'major' THEN 'Operasi mayor'
               WHEN 'minor' THEN 'Operasi minor'
               ELSE 'Lainnya'
           END AS label, COUNT(*)::bigint AS value
           FROM medical_records r
           LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
           WHERE coalesce(r.visibility_scope,'standard')='standard'
             AND ({org_wide} OR lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit}))
           GROUP BY operasi_type
           ORDER BY value DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(ChartPoint {
            label: row.try_get("label")?,
            value: row.try_get("value")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let active_staff_by_unit = db::query!(
        r#"SELECT COALESCE(NULLIF(unit_code, ''), 'Belum diatur') AS label,
                  COUNT(*)::bigint AS value
           FROM user_rh
           WHERE is_active=1 AND ({org_wide} OR lower(coalesce(unit_code,'roxwood'))=lower({unit}))
           GROUP BY unit_code
           ORDER BY value DESC
           LIMIT 8"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(ChartPoint {
            label: row.try_get("label")?,
            value: row.try_get("value")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let pharmacy_breakdown = db::query!(
        r#"SELECT activity_type AS label, COUNT(*)::bigint AS value
           FROM farmasi_activity_history
           WHERE created_at >= CURRENT_TIMESTAMP - INTERVAL '30 days'
             AND ({org_wide} OR lower(coalesce(unit_code,'roxwood'))=lower({unit}))
           GROUP BY activity_type
           ORDER BY value DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(ChartPoint {
            label: row.try_get("label")?,
            value: row.try_get("value")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let pharmacy = PharmacySummary {
        last_30_days_total: pharmacy_breakdown.iter().map(|item| item.value).sum(),
        breakdown: pharmacy_breakdown,
    };

    let (weekly_unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let photos = medic_photos(&weekly_unit).await?;
    let duty_ranking = duty_ranking(user.id as i32, &weekly_unit, org_wide, &photos).await?;
    let weekly = weekly_summary(&weekly_unit, &first, &last, &range, &photos).await?;
    let salary_ranking = match weekly.weeks.last() {
        Some(current) if can_view_salary(&user.role) => Some(salary_ranking(&weekly_unit, current, &photos).await?),
        _ => None,
    };
    let winners = pharmacy_winner_values(&weekly_unit, &first, &last).await?;
    let pharmacy_winners = [
        ("Bulan ini", "monthly_current"),
        ("Bulan lalu", "monthly_last"),
        ("Periode terpilih", "top_earning"),
    ]
    .into_iter()
    .map(|(label, key)| {
        let value = winners.get(key);
        PharmacyWinner {
            label: label.into(),
            photo_url: value.and_then(|v| v["medic_key"].as_str()).and_then(|key| photos.get(key)).cloned(),
            medic: value
                .and_then(|v| v["medic"].as_str())
                .filter(|name| *name != "-")
                .map(str::to_owned),
            bonus: value.and_then(|v| v["bonus_40"].as_f64()).unwrap_or_default(),
        }
    })
    .collect();

    let dashboard = DashboardData {
        full_name: user.full_name.clone(),
        unit_code: user.unit_code.clone(),
        stats,
        monthly_records,
        records_by_type,
        active_staff_by_unit,
        pharmacy,
        duty_ranking,
        salary_ranking,
        weekly,
        pharmacy_winners,
        can_choose_unit: org_wide,
        weekly_unit,
    };

    Ok(inertia::render("Dashboard", props! { dashboard => dashboard }))
}

async fn dashboard_range(filters: &DashboardFilters) -> laravel::Result<(String, String, String)> {
    let requested = filters.range.as_deref().unwrap_or("week4");
    fn valid_date(value: Option<&str>) -> Option<&str> {
        value.filter(|s| {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok_and(|date| date.format("%Y-%m-%d").to_string() == *s)
        })
    }
    let custom_from = valid_date(filters.from.as_deref());
    let custom_to = valid_date(filters.to.as_deref());
    let range = match requested {
        "today" | "yesterday" | "last7" | "week1" | "week2" | "week3" | "week4" | "month1" => requested,
        "custom" if custom_from.is_some() && custom_to.is_some() => requested,
        _ => "week4",
    };
    let from = if range == "custom" { custom_from } else { None };
    let to = if range == "custom" { custom_to } else { None };
    let dates = db::query!(r#"WITH clock AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today)
      SELECT coalesce({from}::date,CASE {range} WHEN 'today' THEN today WHEN 'yesterday' THEN today-1
        WHEN 'last7' THEN today-6 WHEN 'month1' THEN date_trunc('month',today)::date
        WHEN 'week1' THEN date_trunc('week',today)::date-21 WHEN 'week2' THEN date_trunc('week',today)::date-14
        WHEN 'week3' THEN date_trunc('week',today)::date-7 ELSE date_trunc('week',today)::date END)::text AS first,
      coalesce({to}::date,CASE {range} WHEN 'today' THEN today WHEN 'yesterday' THEN today-1 WHEN 'last7' THEN today
        WHEN 'month1' THEN (date_trunc('month',today)+interval '1 month - 1 day')::date
        WHEN 'week1' THEN date_trunc('week',today)::date-15 WHEN 'week2' THEN date_trunc('week',today)::date-8
        WHEN 'week3' THEN date_trunc('week',today)::date-1 ELSE date_trunc('week',today)::date+6 END)::text AS last FROM clock"#)
      .select_one().await?.expect("dashboard date range");
    let first: String = dates.try_get("first")?;
    let last: String = dates.try_get("last")?;
    Ok((first, last, range.to_owned()))
}

type MedicPhotos = HashMap<String, String>;

pub(super) async fn medic_photos(unit: &str) -> laravel::Result<MedicPhotos> {
    db::query!(r#"SELECT staff.id::text AS id FROM user_rh staff
        WHERE lower(coalesce(staff.unit_code,'roxwood'))=lower({unit})
          AND staff.profile_photo LIKE 'profile-photos/'||staff.id||'/%.jpg'
          AND staff.position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
          AND NOT EXISTS (SELECT 1 FROM ems2_roster_historical_members h WHERE h.local_id=staff.id
              AND h.profile_fingerprint=ems2_roster_profile_fingerprint(staff))"#)
        .select().await?.into_iter().map(|row| {
            let id: String = row.try_get("id")?;
            Ok((format!("local:{id}"), format!("/dashboard/medical-directory/{id}/photo?unit={unit}")))
        }).collect()
}

async fn weekly_summary(unit: &str, first: &str, last: &str, range: &str, photos: &MedicPhotos) -> laravel::Result<WeeklySummary> {
    let pharmacy = db::query!(
        r#"WITH period AS (
          SELECT s.* FROM dashboard_pharmacy_sales s WHERE lower(s.unit_code)=lower({unit})
          AND s.created_at>={first}::date AND s.created_at<{last}::date+1
        )
        SELECT count(DISTINCT medic_name COLLATE ems2_pharmacy_ai_ci)::bigint AS medics,
          count(DISTINCT upper(trim(consumer_name)) COLLATE ems2_pharmacy_ai_ci)::bigint AS consumers,
          count(*) FILTER (WHERE upper(trim(package_name))='PAKET A')::bigint AS paket_a,
          count(*) FILTER (WHERE upper(trim(package_name))='PAKET B')::bigint AS paket_b,
          coalesce(sum(qty_bandage),0)::bigint AS bandage, coalesce(sum(qty_painkiller),0)::bigint AS painkiller,
          coalesce(sum(qty_ifaks),0)::bigint AS ifaks, count(*)::bigint AS transactions,
          coalesce(sum(qty_bandage+qty_painkiller+qty_ifaks),0)::bigint AS items,
          coalesce(sum(price),0)::bigint AS income,
          round(coalesce(sum(price),0)*0.4)::bigint AS bonus,
          round(coalesce(sum(price),0)*0.6)::bigint AS profit FROM period"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let pharmacy = [
        ("Total Medis Melayani", "medics"),
        ("Total Konsumen Farmasi", "consumers"),
        ("Paket A Terjual", "paket_a"),
        ("Paket B Terjual", "paket_b"),
        ("Bandage Terjual", "bandage"),
        ("Painkiller Terjual", "painkiller"),
        ("IFAKS Terjual", "ifaks"),
        ("Total Transaksi", "transactions"),
        ("Total Item Terjual", "items"),
        ("Total Pemasukan", "income"),
        ("Bonus Medis (40%)", "bonus"),
        ("Keuntungan Perusahaan (60%)", "profit"),
    ]
    .into_iter()
    .map(|(label, key)| -> laravel::Result<ChartPoint> {
        Ok(ChartPoint {
            label: label.into(),
            value: pharmacy.try_get(key)?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let medical = db::query!(
        r#"WITH period AS (
          SELECT s.* FROM visible_ems_sales s WHERE lower(s.unit_code)=lower({unit})
          AND s.created_at>={first}::date AND s.created_at<{last}::date+1
        )
        SELECT count(*) FILTER (WHERE upper(medicine_usage) LIKE '%P3K%')::bigint AS p3k,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%BANDAGE%')::bigint AS bandage,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%GAUZE%')::bigint AS gauze,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%IODINE%')::bigint AS iodine,
          count(*) FILTER (WHERE upper(medicine_usage) LIKE '%SYRINGE%')::bigint AS syringe,
          count(*) FILTER (WHERE lower(operasi_tingkat)='plastik')::bigint AS plastik,
          count(*) FILTER (WHERE lower(operasi_tingkat)='ringan')::bigint AS ringan,
          count(*) FILTER (WHERE lower(operasi_tingkat)='berat')::bigint AS berat FROM period"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let medical = [
        ("Total P3K", "p3k"),
        ("Total Bandage", "bandage"),
        ("Total Gauze", "gauze"),
        ("Total Iodine", "iodine"),
        ("Total Syringe", "syringe"),
        ("Operasi Plastik", "plastik"),
        ("Operasi Ringan", "ringan"),
        ("Operasi Berat", "berat"),
    ]
    .into_iter()
    .map(|(label, key)| -> laravel::Result<ChartPoint> {
        Ok(ChartPoint {
            label: label.into(),
            value: medical.try_get(key)?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let weeks = db::query!(
        r#"WITH clock AS (SELECT date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') AS start),
        weeks AS (SELECT generate_series(start-interval '3 weeks',start,interval '1 week') AS start FROM clock)
        SELECT weeks.start::date::text AS start,(weeks.start+interval '6 days')::date::text AS finish,
          coalesce((SELECT sum(s.price) FROM dashboard_pharmacy_sales s WHERE lower(s.unit_code)=lower({unit})
            AND s.created_at>=weeks.start AND s.created_at<weeks.start+interval '1 week'),0)::bigint AS income,
          winner.medic_key,winner.medic_name AS winner,coalesce(winner.bonus,0)::bigint AS bonus
        FROM weeks LEFT JOIN LATERAL (
          SELECT medic_key,(array_agg(medic_name ORDER BY medic_name COLLATE ems2_pharmacy_ai_ci DESC NULLS LAST, medic_name COLLATE "C" ASC) FILTER (WHERE medic_name IS NOT NULL))[1] AS medic_name,round(sum(price)*0.4)::bigint AS bonus FROM dashboard_pharmacy_sales
          WHERE lower(unit_code)=lower({unit}) AND created_at>=weeks.start
            AND created_at<weeks.start+interval '1 week'
          GROUP BY medic_key ORDER BY sum(price) DESC,1 LIMIT 1
        ) winner ON true ORDER BY weeks.start"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<WeeklyResult> {
        Ok(WeeklyResult {
            photo_url: row.try_get::<Option<String>>("medic_key")?.and_then(|key| photos.get(&key).cloned()),
            start: row.try_get("start")?,
            end: row.try_get("finish")?,
            income: row.try_get("income")?,
            winner: row.try_get("winner")?,
            bonus: row.try_get("bonus")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(WeeklySummary {
        range: range.to_owned(),
        start: first.to_owned(),
        end: last.to_owned(),
        pharmacy,
        medical,
        weeks,
    })
}

fn indonesian_short_date(date: &str) -> String {
    let Ok(date) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") else {
        return date.to_owned();
    };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    format!(
        "{:02} {} {:02}",
        date.day(),
        months[date.month0() as usize],
        date.year().rem_euclid(100)
    )
}

#[cfg(test)]
mod date_label_tests {
    use super::indonesian_short_date;

    #[test]
    fn labels_match_php_short_indonesian_dates() {
        assert_eq!(indonesian_short_date("2026-04-28"), "28 Apr 26");
        assert_eq!(indonesian_short_date("2026-08-05"), "05 Agu 26");
        assert_eq!(indonesian_short_date("2027-01-01"), "01 Jan 27");
    }
}

async fn legacy_summary(
    user: &UserRh,
    filters: DashboardFilters,
    session: &Session,
    medical_only: bool,
) -> laravel::Result<Json<Value>> {
    let user_id = user.id as i32;
    let trainee: bool = db::query!(
        "SELECT lower(trim(coalesce(position,''))) IN ('trainee','training') AS trainee FROM user_rh WHERE id={user_id}"
    )
    .select_one()
    .await?
    .or_abort(403)?
    .try_get("trainee")?;
    if trainee && !medical_only {
        laravel::abort!(403);
    }
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, filters.unit.as_deref(), session, true).await?;
    let (first, last, range) = dashboard_range(&filters).await?;
    let summary = weekly_summary(&unit, &first, &last, &range, &MedicPhotos::new()).await?;
    let medical = &summary.medical;
    let rekap_medis = json!({
        "p3k":medical[0].value,"bandage":medical[1].value,"gauze":medical[2].value,
        "iodine":medical[3].value,"syringe":medical[4].value,"operasi_plastik":medical[5].value,
        "operasi_ringan":medical[6].value,"operasi_berat":medical[7].value
    });
    if medical_only {
        return Ok(Json(
            json!({"rekap_medis":rekap_medis,"chart_weekly":{"labels":[],"values":[]},"weekly_winner":[]}),
        ));
    }
    let winner_values = pharmacy_winner_values(&unit, &first, &last).await?;
    let mut weekly_winner = serde_json::Map::new();
    let mut labels = Vec::new();
    let mut values = Vec::new();
    for week in &summary.weeks {
        let label = format!(
            "{} - {}",
            indonesian_short_date(&week.start),
            indonesian_short_date(&week.end)
        );
        let key = format!("week:{}", week.start);
        let value = winner_values.get(&key);
        weekly_winner.insert(
            label.clone(),
            value
                .cloned()
                .unwrap_or_else(|| json!({"medic":"-","total_sales":0,"bonus_40":0})),
        );
        labels.push(label);
        values.push(week.income);
    }
    let pharmacy = &summary.pharmacy;
    let income = pharmacy[9].value;
    let monthly = |key: &str| {
        let v = winner_values.get(key);
        json!({"medic":v.and_then(|x| x["medic"].as_str()).unwrap_or("-"),"bonus_40":v.and_then(|x| x["bonus_40"].as_f64()).unwrap_or(0.0)})
    };
    let top = winner_values.get("top_earning");
    Ok(Json(json!({
        "total_medic":pharmacy[0].value,"total_consumer":pharmacy[1].value,"total_transaksi":pharmacy[7].value,
        "total_item":pharmacy[8].value,"total_income":income,"total_bonus":income as f64*0.4,
        "company_profit":income as f64*0.6,"total_bandage":pharmacy[4].value,"total_painkiller":pharmacy[5].value,
        "total_ifaks":pharmacy[6].value,"total_paket_a":pharmacy[2].value,"total_paket_b":pharmacy[3].value,
        "rekap_medis":rekap_medis,"weekly_winner":weekly_winner,"monthly_current":monthly("monthly_current"),
        "monthly_last":monthly("monthly_last"),"top_earning":{"medic":top.and_then(|x| x["medic"].as_str()).unwrap_or("-"),
        "bonus":top.and_then(|x| x["bonus_40"].as_f64()).unwrap_or(0.0)},"chart_weekly":{"labels":labels,"values":values}
    })))
}

async fn pharmacy_winner_values(
    unit: &str,
    first: &str,
    last: &str,
) -> laravel::Result<serde_json::Map<String, Value>> {
    let winners = db::query!(
        r#"WITH clock AS (
        SELECT date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') AS month
      ), periods AS (
        SELECT 'monthly_current' AS period,month AS start,month+interval '1 month' AS finish FROM clock
        UNION ALL SELECT 'monthly_last',month-interval '1 month',month FROM clock
        UNION ALL SELECT 'top_earning',{first}::date::timestamp,({last}::date+1)::timestamp
        UNION ALL SELECT 'week:'||w.start::date::text,w.start,w.start+interval '1 week'
          FROM clock CROSS JOIN LATERAL generate_series(
            date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '3 weeks',
            date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),interval '1 week') w(start)
      ) SELECT p.period, winner.medic_key, winner.name, coalesce(winner.total,0)::float8 AS total
      FROM periods p LEFT JOIN LATERAL (
        SELECT s.medic_key,(array_agg(medic_name ORDER BY medic_name COLLATE ems2_pharmacy_ai_ci DESC NULLS LAST, medic_name COLLATE "C" ASC) FILTER (WHERE medic_name IS NOT NULL))[1] AS name,sum(price) AS total FROM dashboard_pharmacy_sales s
        WHERE lower(s.unit_code)=lower({unit}) AND s.created_at>=p.start AND s.created_at<p.finish
        GROUP BY s.medic_key ORDER BY sum(price) DESC,1 LIMIT 1
      ) winner ON true"#
    )
    .select()
    .await?;
    let mut winner_values = serde_json::Map::new();
    for row in winners {
        let key: String = row.try_get("period")?;
        let name: Option<String> = row.try_get("name")?;
        let total: f64 = row.try_get("total")?;
        let mut value = json!({"medic":name.unwrap_or_else(|| "-".into()),"bonus_40":total * 0.4,"total_sales":total});
        if !key.starts_with("week:") {
            value["medic_key"] = json!(row.try_get::<Option<String>>("medic_key")?);
        }
        winner_values.insert(key, value);
    }
    Ok(winner_values)
}

pub async fn legacy_data(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<DashboardFilters>,
    session: Session,
) -> laravel::Result<Json<Value>> {
    legacy_summary(&user, filters, &session, false).await
}

pub async fn legacy_medical_data(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<DashboardFilters>,
    session: Session,
) -> laravel::Result<Json<Value>> {
    legacy_summary(&user, filters, &session, true).await
}

fn is_org_wide_role(role: &str) -> bool {
    matches!(role, "Vice Director" | "Director")
}

fn can_view_salary(role: &str) -> bool {
    is_org_wide_role(role)
        || matches!(
            role,
            "Staff Manager" | "Assisten Manager" | "Lead Manager" | "Head Manager" | "Manager"
        )
}

async fn duty_ranking(user_id: i32, unit: &str, org_wide: bool, photos: &MedicPhotos) -> laravel::Result<Vec<DutyRank>> {
    let rows = db::query!(
        r#"SELECT MAX(medic_name) AS full_name, 'local:' || MAX(local_user_id)::text AS medic_key,
          ROUND((SUM(COALESCE(duration_seconds, CASE WHEN session_end IS NULL THEN
            GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start)), 0)::bigint ELSE 0 END)) / 3600.0)::numeric, 1)::double precision AS hours
        FROM dashboard_work_sessions
        WHERE unit_code=LOWER({unit})
          AND session_start >= date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
          AND session_start < date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 month'
          AND ({org_wide} OR local_user_id={user_id})
        GROUP BY COALESCE('local:' || local_user_id::text, source_key)
        ORDER BY hours DESC, full_name
        LIMIT 10"#
    )
    .select()
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(DutyRank {
                photo_url: row.try_get::<Option<String>>("medic_key")?.and_then(|key| photos.get(&key).cloned()),
                full_name: row.try_get("full_name")?,
                hours: row.try_get("hours")?,
            })
        })
        .collect()
}

async fn salary_ranking(unit: &str, week: &WeeklyResult, photos: &MedicPhotos) -> laravel::Result<SalarySummary> {
    let (start, end) = (&week.start, &week.end);
    let mut rows = db::query!(
        r#"SELECT medic_name AS full_name, SUM(bonus_40)::bigint AS amount,
          CASE WHEN count(medic_user_id)=count(*) AND min(medic_user_id)=max(medic_user_id)
            THEN 'local:' || min(medic_user_id)::text END AS medic_key
        FROM dashboard_salary
        WHERE unit_code=LOWER({unit}) AND period_start={start}::date AND period_end={end}::date
        GROUP BY medic_name ORDER BY amount DESC, full_name LIMIT 10"#
    )
    .select()
    .await?;
    let estimated = rows.is_empty();
    if estimated {
        rows = db::query!(
            r#"SELECT medic_key, min(trim(medic_name) COLLATE "C") AS full_name, floor(sum(price)*0.4)::bigint AS amount
            FROM dashboard_pharmacy_sales
            WHERE lower(unit_code)=lower({unit}) AND created_at>={start}::date AND created_at<{end}::date+1
              AND nullif(trim(medic_name),'') IS NOT NULL
            GROUP BY medic_key, CASE WHEN medic_key IS NULL THEN lower(trim(medic_name)) END
            ORDER BY amount DESC, full_name LIMIT 10"#
        )
        .select()
        .await?;
    }
    let ranking = rows
        .into_iter()
        .map(|row| {
            Ok(SalaryRank {
                photo_url: row.try_get::<Option<String>>("medic_key")?.and_then(|key| photos.get(&key).cloned()),
                full_name: row.try_get("full_name")?,
                amount: row.try_get("amount")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(SalarySummary {
        start: start.clone(),
        end: end.clone(),
        estimated,
        ranking,
    })
}
