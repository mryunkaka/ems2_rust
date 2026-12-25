use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, Redirect};
use laravel::prelude::{Session, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct AuditFilters {
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    pub(super) range: Option<String>,
    #[validate(date)]
    pub(super) from: Option<String>,
    #[validate(date)]
    pub(super) to: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    medic: Option<i32>,
    #[validate(date)]
    focus_date: Option<String>,
    focus_medic: Option<i32>,
    #[validate(date)]
    day: Option<String>,
    #[validate(one_of("source", "local"))]
    view: Option<String>,
    #[validate(max_length(1200))]
    medic_ids: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AuditReviewInput {
    #[validate(one_of("source", "local"))]
    view: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(required, date)]
    day: String,
    #[validate(required)]
    medic: i32,
    #[validate(
        required,
        one_of(
            "pending",
            "clarified",
            "manual_entry_after_service",
            "system_gap",
            "confirmed_violation",
            "cleared"
        )
    )]
    status: String,
    #[validate(max_length(4000))]
    question_prompt: Option<String>,
    #[validate(max_length(4000))]
    medic_statement: Option<String>,
    #[validate(max_length(4000))]
    reviewer_notes: Option<String>,
}

#[derive(Serialize)]
struct Daily {
    day: String,
    transactions: i64,
    medics: i64,
    revenue: i64,
    score: i64,
}

#[derive(Serialize)]
struct Ranking {
    day: String,
    medic: i32,
    name: String,
    transactions: i64,
    revenue: i64,
    under_ten: i64,
    under_sixty: i64,
    same_package: i64,
    batches: i64,
    batch_rows: i64,
    max_batch: i64,
    suspicious: i64,
    score: i64,
    level: i64,
    status: Option<String>,
    question_prompt: Option<String>,
    medic_statement: Option<String>,
    reviewer_notes: Option<String>,
}

#[derive(Serialize)]
struct Transaction {
    id: i32,
    time: String,
    consumer: String,
    package: String,
    price: i32,
    reason: String,
    previous_consumer: Option<String>,
    previous_package: Option<String>,
    previous_time: Option<String>,
    gap_seconds: Option<i64>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    laravel::prelude::Query(filters): laravel::prelude::Query<AuditFilters>,
) -> laravel::Result<Page> {
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let (unit, can_choose_unit) = audit_unit(&user, filters.unit.as_deref(), &session, true).await?;
    let source = filters.view.as_deref() != Some("local");
    let range = filters.range.unwrap_or_else(|| "week3".into());
    let effective_range = if range == "custom" && (filters.from.is_none() || filters.to.is_none()) {
        "week4"
    } else {
        &range
    };
    let (from, to) =
        super::date_ranges::calendar_period(effective_range, filters.from.as_deref(), filters.to.as_deref()).await?;
    if from > to {
        invalid!(from => "Tanggal awal harus sebelum tanggal akhir.");
    }
    let mut daily = db::query!(
        r#"WITH audit_sales AS (
          SELECT created_at,medic_user_id,price,unit_code FROM sales s WHERE NOT {source}::boolean
            OR ((audit_origin='rust' OR s.created_at > coalesce((SELECT max(created_at) FROM ems2_pharmacy_audit_sales), '-infinity'::timestamp)) AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales e WHERE e.tx_hash=s.tx_hash))
          UNION ALL SELECT created_at,source_medic_id,price,unit_code FROM ems2_pharmacy_audit_sales WHERE {source}::boolean
        ) SELECT created_at::date::text AS day, count(*) AS transactions,
        count(DISTINCT medic_user_id) AS medics, coalesce(sum(price),0)::bigint AS revenue
        FROM audit_sales WHERE coalesce(unit_code,'roxwood') = {unit}
        AND created_at >= {from}::date AND created_at < {to}::date + 1
        GROUP BY created_at::date ORDER BY created_at::date DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Daily> {
        Ok(Daily {
            day: r.try_get("day")?,
            transactions: r.try_get("transactions")?,
            medics: r.try_get("medics")?,
            revenue: r.try_get("revenue")?,
            score: 0,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let rankings = rankings(&unit, &from, &to, source).await?;
    for day in &mut daily {
        day.score = rankings.iter().filter(|r| r.day == day.day).map(|r| r.score).sum();
    }
    let mut transactions = Vec::new();
    if let (Some(medic), Some(day)) = (filters.medic, filters.day) {
        if day < from || day > to {
            invalid!(day => "Tanggal detail di luar rentang audit.");
        }
        transactions = transactions_for(&unit, medic, &day, source).await?;
    }
    let focus_day = filters.focus_date.filter(|day| day >= &from && day <= &to);
    let focus_medic = if let Some(source_id) = filters.focus_medic.filter(|id| *id > 0) {
        if source {
            let row = db::query!("SELECT min(coalesce(local_medic_id,-source_medic_id)) AS medic FROM ems2_pharmacy_audit_sales WHERE coalesce(unit_code,'roxwood')={unit} AND source_medic_id={source_id}")
                .select_one().await?;
            row.and_then(|r| r.try_get::<Option<i32>>("medic").ok().flatten())
        } else {
            Some(source_id)
        }
    } else {
        None
    };
    Ok(inertia::render(
        "PharmacyAudits",
        props! { daily, rankings, transactions, range, from, to, unit, can_choose_unit, source, focus_day, focus_medic },
    ))
}

pub async fn transactions(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    laravel::prelude::Query(filters): laravel::prelude::Query<AuditFilters>,
) -> laravel::Result<Json<serde_json::Value>> {
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let (unit, _) = audit_unit(&user, filters.unit.as_deref(), &session, false).await?;
    let (Some(medic), Some(day), Some(from), Some(to)) = (filters.medic, filters.day, filters.from, filters.to) else {
        laravel::abort!(422);
    };
    if medic == 0 || (medic < 0 && filters.view.as_deref() == Some("local")) || day < from || day > to {
        laravel::abort!(422);
    }
    Ok(Json(
        serde_json::json!({ "transactions": transactions_for(&unit, medic, &day, filters.view.as_deref() != Some("local")).await? }),
    ))
}

async fn transactions_for(unit: &str, medic: i32, day: &str, source: bool) -> laravel::Result<Vec<Transaction>> {
    let transactions = db::query!(
        r#"WITH audit_sales AS (
          SELECT id,created_at,consumer_name,package_name,price,unit_code,medic_user_id FROM sales s WHERE NOT {source}::boolean
            OR ((audit_origin='rust' OR s.created_at > coalesce((SELECT max(created_at) FROM ems2_pharmacy_audit_sales), '-infinity'::timestamp)) AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales e WHERE e.tx_hash=s.tx_hash))
          UNION ALL SELECT source_id,created_at,consumer_name,package_name,price,unit_code,
            coalesce(local_medic_id,-source_medic_id) FROM ems2_pharmacy_audit_sales WHERE {source}::boolean
        ), ordered AS (
          SELECT id, created_at, consumer_name, package_name, price,
            lag(consumer_name) OVER (ORDER BY created_at,id) AS prev_consumer,
            lag(package_name) OVER (ORDER BY created_at,id) AS prev_package,
            lag(created_at) OVER (ORDER BY created_at,id) AS prev_at,
            floor(extract(epoch FROM created_at - lag(created_at) OVER (ORDER BY created_at,id)))::bigint AS diff_sec
          FROM audit_sales WHERE coalesce(unit_code,'roxwood') = {unit} AND medic_user_id = {medic}
            AND created_at >= {day}::date AND created_at < {day}::date + 1
        ), reasons AS (
          SELECT *, CASE
            WHEN diff_sec = 0 AND consumer_name COLLATE ems2_pharmacy_ai_ci = prev_consumer THEN 'Same consumer same-second'
            WHEN diff_sec = 0 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer THEN 'Beda konsumen di detik yang sama'
            WHEN diff_sec < 10 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer THEN 'Beda konsumen di bawah 10 detik'
            WHEN diff_sec BETWEEN 10 AND 59 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer THEN 'Beda konsumen 10-59 detik'
            WHEN diff_sec BETWEEN 60 AND 300 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer AND package_name COLLATE ems2_pharmacy_ai_ci = prev_package
              THEN 'Beda konsumen 1-5 menit dengan paket sama'
          END AS reason FROM ordered
        ) SELECT id, created_at::text AS time, consumer_name, package_name, price, reason,
          prev_consumer, prev_package, prev_at::text AS previous_time, diff_sec
          FROM reasons WHERE reason IS NOT NULL ORDER BY created_at DESC,id DESC LIMIT 300"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Transaction> {
        Ok(Transaction {
            id: r.try_get("id")?,
            time: r.try_get("time")?,
            consumer: r.try_get("consumer_name")?,
            package: r.try_get("package_name")?,
            price: r.try_get("price")?,
            reason: r.try_get("reason")?,
            previous_consumer: r.try_get("prev_consumer")?,
            previous_package: r.try_get("prev_package")?,
            previous_time: r.try_get("previous_time")?,
            gap_seconds: r.try_get("diff_sec")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(transactions)
}

async fn rankings(unit: &str, from: &str, to: &str, source: bool) -> laravel::Result<Vec<Ranking>> {
    db::query!(r#"WITH audit_sales AS (
        SELECT id,created_at,medic_user_id,medic_name,consumer_name,package_name,price,unit_code,
          NULL::integer AS source_medic_id
        FROM sales s WHERE NOT {source}::boolean
          OR ((audit_origin='rust' OR s.created_at > coalesce((SELECT max(created_at) FROM ems2_pharmacy_audit_sales), '-infinity'::timestamp)) AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales e WHERE e.tx_hash=s.tx_hash))
        UNION ALL SELECT source_id,created_at,coalesce(local_medic_id,-source_medic_id),medic_name,
          consumer_name,package_name,price,unit_code,source_medic_id FROM ems2_pharmacy_audit_sales WHERE {source}::boolean
      ), ordered AS (
        SELECT id, created_at::date AS day, medic_user_id AS medic, source_medic_id, medic_name, consumer_name, package_name, price, created_at,
          lag(consumer_name) OVER (PARTITION BY medic_user_id ORDER BY created_at,id) AS prev_consumer,
          lag(package_name) OVER (PARTITION BY medic_user_id ORDER BY created_at,id) AS prev_package,
          floor(extract(epoch FROM created_at - lag(created_at) OVER (PARTITION BY medic_user_id ORDER BY created_at,id)))::bigint AS diff_sec
        FROM audit_sales WHERE coalesce(unit_code,'roxwood') = {unit}
          AND created_at >= {from}::date AND created_at < {to}::date + 1
      ), batch_base AS (
        SELECT created_at::date AS day, medic_user_id AS medic, created_at, count(*) AS rows,
          count(DISTINCT consumer_name COLLATE ems2_pharmacy_ai_ci) AS consumers
        FROM audit_sales WHERE coalesce(unit_code,'roxwood') = {unit}
          AND created_at >= {from}::date AND created_at < {to}::date + 1
        GROUP BY created_at::date,medic_user_id,created_at
      ), batches AS (
        SELECT day,medic,count(*) AS events,sum(rows)::bigint AS batch_rows,max(rows) AS max_batch FROM batch_base
        WHERE rows >= 3 AND consumers >= 2 GROUP BY day,medic
      ), totals AS (
        SELECT o.day,o.medic,min(o.source_medic_id) AS source_medic_id,(array_agg(o.medic_name ORDER BY o.medic_name COLLATE ems2_pharmacy_ai_ci DESC NULLS LAST,
          o.id ASC))[1] AS name,count(*) AS transactions,sum(o.price)::bigint AS revenue,
          count(*) FILTER (WHERE diff_sec < 10 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer) AS under_ten,
          count(*) FILTER (WHERE diff_sec BETWEEN 10 AND 59 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer) AS under_sixty,
          count(*) FILTER (WHERE diff_sec BETWEEN 60 AND 300 AND consumer_name COLLATE ems2_pharmacy_ai_ci <> prev_consumer AND package_name COLLATE ems2_pharmacy_ai_ci = prev_package) AS same_package,
          coalesce(max(b.events),0)::bigint AS batches,coalesce(max(b.batch_rows),0)::bigint AS batch_rows,coalesce(max(b.max_batch),0)::bigint AS max_batch
        FROM ordered o LEFT JOIN batches b ON b.day=o.day AND b.medic=o.medic
        WHERE o.medic IS NOT NULL GROUP BY o.day,o.medic
      ), scored AS (
        SELECT *, (under_ten * 12 + under_sixty * 5 + same_package * 3 + batches * 18 + max_batch * 2)::bigint AS score,
          (under_ten + under_sixty + same_package)::bigint AS suspicious FROM totals
      ), levels AS (
        SELECT *, CASE WHEN under_ten >= 3 OR batches >= 1 OR max_batch >= 10 OR score >= 80 THEN 3
          WHEN under_ten >= 1 OR score >= 35 THEN 2 ELSE 1 END AS level FROM scored WHERE score > 0
      ) SELECT t.day::text AS day,t.medic,coalesce(t.name,'') AS name,t.transactions,t.revenue,
        t.under_ten,t.under_sixty,t.same_package,t.batches,t.batch_rows,t.max_batch,t.suspicious,t.score,t.level,
        coalesce(r.status,sr.status,ps.status) AS status,
        CASE WHEN r.id IS NOT NULL THEN r.question_prompt WHEN sr.source_medic_id IS NOT NULL THEN sr.question_prompt ELSE ps.question_prompt END AS question_prompt,
        CASE WHEN r.id IS NOT NULL THEN r.medic_statement WHEN sr.source_medic_id IS NOT NULL THEN sr.medic_statement ELSE ps.medic_statement END AS medic_statement,
        CASE WHEN r.id IS NOT NULL THEN r.reviewer_notes WHEN sr.source_medic_id IS NOT NULL THEN sr.reviewer_notes ELSE ps.reviewer_notes END AS reviewer_notes
      FROM levels t LEFT JOIN farmasi_audit_reviews r ON r.unit_code = {unit} AND r.review_date = t.day AND r.medic_user_id = t.medic
      LEFT JOIN ems2_pharmacy_source_reviews sr ON {source}::boolean AND sr.unit_code={unit}
        AND sr.review_date=t.day AND sr.source_medic_id=t.source_medic_id
      LEFT JOIN ems2_pharmacy_review_snapshots ps ON {source}::boolean AND ps.unit_code={unit}
        AND ps.review_date=t.day AND ps.source_medic_id=t.source_medic_id
      ORDER BY t.level DESC,t.score DESC,t.day DESC"#).select().await?.into_iter()
      .map(|r| -> laravel::Result<Ranking> {
        Ok(Ranking { day: r.try_get("day")?, medic: r.try_get("medic")?, name: r.try_get("name")?,
          transactions: r.try_get("transactions")?, revenue: r.try_get("revenue")?,
          under_ten: r.try_get("under_ten")?, under_sixty: r.try_get("under_sixty")?,
          same_package: r.try_get("same_package")?, batches: r.try_get("batches")?, batch_rows: r.try_get("batch_rows")?,
          max_batch: r.try_get("max_batch")?, suspicious: r.try_get("suspicious")?,
          score: r.try_get("score")?, level: r.try_get("level")?,
          status: r.try_get("status")?, question_prompt: r.try_get("question_prompt")?,
          medic_statement: r.try_get("medic_statement")?, reviewer_notes: r.try_get("reviewer_notes")? })
      }).collect()
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<AuditReviewInput>,
) -> laravel::Result<Redirect> {
    save_review(&user, &session, form).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAuditReview {
    #[validate(required, one_of("1"))]
    save_farmasi_audit_review: String,
    #[validate(required, date)]
    review_date: String,
    #[validate(required, min_value(1))]
    medic_user_id: i32,
    #[validate(
        required,
        one_of(
            "pending",
            "clarified",
            "manual_entry_after_service",
            "system_gap",
            "confirmed_violation",
            "cleared"
        )
    )]
    status: String,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(max_length(4000))]
    question_prompt: Option<String>,
    #[validate(max_length(4000))]
    medic_statement: Option<String>,
    #[validate(max_length(4000))]
    reviewer_notes: Option<String>,
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyAuditReview>,
) -> laravel::Result<Redirect> {
    let _ = form.save_farmasi_audit_review;
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let (unit, _) = audit_unit(&user, form.unit.as_deref(), &session, false).await?;
    let source_medic = form.medic_user_id;
    let linked = db::query!(
        r#"SELECT min(local_medic_id) AS medic, count(DISTINCT local_medic_id) AS matches
           FROM ems2_pharmacy_audit_sales
           WHERE unit_code={unit} AND source_medic_id={source_medic}
             AND created_at >= {form.review_date}::date AND created_at < {form.review_date}::date + 1"#
    )
    .select_one()
    .await?
    .expect("aggregate result");
    let matches: i64 = linked.try_get("matches")?;
    let medic: Option<i32> = linked.try_get("medic")?;
    let medic = if matches == 1 {
        medic.expect("unique linked medic")
    } else if matches == 0 && source_medic > 0 {
        -source_medic
    } else {
        invalid!(medic_user_id => "Identitas medis sumber belum memiliki tautan akun lokal yang unik.");
    };
    save_review(
        &user,
        &session,
        AuditReviewInput {
            view: Some("source".into()),
            unit: Some(unit),
            from: form.from,
            to: form.to,
            day: form.review_date,
            medic,
            status: form.status,
            question_prompt: form.question_prompt,
            medic_statement: form.medic_statement,
            reviewer_notes: form.reviewer_notes,
        },
    )
    .await
}

async fn save_review(user: &UserRh, session: &Session, form: AuditReviewInput) -> laravel::Result<Redirect> {
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let (unit, _) = audit_unit(user, form.unit.as_deref(), session, false).await?;
    let from = form.from.as_deref().unwrap_or(&form.day);
    let to = form.to.as_deref().unwrap_or(&form.day);
    if from > form.day.as_str() || to < form.day.as_str() {
        invalid!(day => "Tanggal review di luar rentang audit.");
    }
    let source_medic = form.medic.checked_neg().filter(|id| *id > 0);
    if form.medic == 0 || (form.medic < 0 && (form.view.as_deref() == Some("local") || source_medic.is_none())) {
        invalid!(medic => "Identitas medis belum dapat ditautkan ke akun lokal.");
    }
    let rows = rankings(&unit, from, to, form.view.as_deref() != Some("local")).await?;
    let Some(row) = rows.iter().find(|r| r.medic == form.medic && r.day == form.day) else {
        invalid!(medic => "Transaksi medis pada tanggal tersebut tidak ditemukan.");
    };
    let score = i32::try_from(row.score).unwrap_or(i32::MAX);
    let suspicious = i32::try_from(row.suspicious).unwrap_or(i32::MAX);
    let batches = i32::try_from(row.batches).unwrap_or(i32::MAX);
    let actor = user.id as i32;
    if let Some(source_medic) = source_medic {
        db::query!(
            r#"INSERT INTO ems2_pharmacy_source_reviews
          (unit_code,review_date,source_medic_id,anomaly_score_snapshot,suspicious_tx_count,
           same_second_batch_count,status,question_prompt,medic_statement,reviewer_notes,reviewed_by,reviewed_at)
          VALUES ({unit},{form.day}::date,{source_medic},{score},{suspicious},{batches},{form.status},
            {form.question_prompt},{form.medic_statement},{form.reviewer_notes},{actor},CURRENT_TIMESTAMP)
          ON CONFLICT (unit_code,review_date,source_medic_id) DO UPDATE SET
            anomaly_score_snapshot=EXCLUDED.anomaly_score_snapshot,suspicious_tx_count=EXCLUDED.suspicious_tx_count,
            same_second_batch_count=EXCLUDED.same_second_batch_count,status=EXCLUDED.status,
            question_prompt=EXCLUDED.question_prompt,medic_statement=EXCLUDED.medic_statement,
            reviewer_notes=EXCLUDED.reviewer_notes,reviewed_by=EXCLUDED.reviewed_by,
            reviewed_at=EXCLUDED.reviewed_at,updated_at=CURRENT_TIMESTAMP"#
        )
        .statement()
        .await?;
        return Ok(review_redirect(from, to, &unit, form.view.as_deref()));
    }
    let loss = 0_i32;
    db::query!(
        r#"INSERT INTO farmasi_audit_reviews
      (unit_code,review_date,medic_user_id,anomaly_score_snapshot,suspicious_tx_count,same_second_batch_count,
       estimated_loss_amount,status,question_prompt,medic_statement,reviewer_notes,reviewed_by,reviewed_at)
      VALUES ({unit},{form.day}::date,{form.medic},{score},{suspicious},{batches},{loss},{form.status},
        {form.question_prompt},{form.medic_statement},{form.reviewer_notes},{actor},CURRENT_TIMESTAMP)
      ON CONFLICT (unit_code,review_date,medic_user_id) DO UPDATE SET
        anomaly_score_snapshot=EXCLUDED.anomaly_score_snapshot,suspicious_tx_count=EXCLUDED.suspicious_tx_count,
        same_second_batch_count=EXCLUDED.same_second_batch_count,estimated_loss_amount=EXCLUDED.estimated_loss_amount,
        status=EXCLUDED.status,question_prompt=EXCLUDED.question_prompt,medic_statement=EXCLUDED.medic_statement,
        reviewer_notes=EXCLUDED.reviewer_notes,reviewed_by=EXCLUDED.reviewed_by,reviewed_at=EXCLUDED.reviewed_at"#
    )
    .statement()
    .await?;
    Ok(review_redirect(from, to, &unit, form.view.as_deref()))
}

fn review_redirect(from: &str, to: &str, unit: &str, view: Option<&str>) -> Redirect {
    Redirect::to(&format!(
        "/dashboard/pharmacy-billing-audit?range=custom&from={from}&to={to}&unit={unit}&view={}",
        if view == Some("local") { "local" } else { "source" }
    ))
    .with("status", "Review investigasi berhasil disimpan.")
}

async fn audit_unit(
    user: &UserRh,
    requested: Option<&str>,
    session: &Session,
    remember: bool,
) -> laravel::Result<(String, bool)> {
    let (unit, all) = crate::http::unit_scope::selected_in_session(user, requested, session, remember).await?;
    if !all && requested.is_some_and(|value| value != unit) {
        laravel::abort!(403);
    }
    Ok((unit, all))
}

pub async fn duty(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    laravel::prelude::Query(filters): laravel::prelude::Query<AuditFilters>,
) -> laravel::Result<Json<serde_json::Value>> {
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let (unit, _) = audit_unit(&user, filters.unit.as_deref(), &session, false).await?;
    let (Some(from), Some(to)) = (filters.from, filters.to) else {
        laravel::abort!(422);
    };
    if from > to {
        laravel::abort!(422);
    }
    let requested: Vec<i64> = filters
        .medic_ids
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter_map(|id| id.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
        .fold(Vec::new(), |mut ids, id| {
            if ids.len() < 100 && !ids.contains(&id) {
                ids.push(id);
            }
            ids
        });
    if requested.is_empty() {
        return Ok(Json(
            serde_json::json!({"success": true, "seconds": {}, "duty_hours": {}}),
        ));
    }
    let source = filters.view.as_deref() != Some("local");
    let permitted = db::query!(
        r#"WITH audit_sales AS (
        SELECT medic_user_id,created_at,unit_code FROM sales s WHERE NOT {source}::boolean
          OR ((audit_origin='rust' OR s.created_at > coalesce((SELECT max(created_at) FROM ems2_pharmacy_audit_sales), '-infinity'::timestamp)) AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales e WHERE e.tx_hash=s.tx_hash))
        UNION ALL SELECT coalesce(local_medic_id,-source_medic_id),created_at,unit_code
          FROM ems2_pharmacy_audit_sales WHERE {source}::boolean
      ) SELECT DISTINCT medic_user_id::bigint AS id FROM audit_sales
        WHERE coalesce(unit_code,'roxwood')={unit} AND created_at >= {from}::date
          AND created_at < {to}::date + 1 AND medic_user_id IS NOT NULL"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| row.try_get::<i64>("id"))
    .collect::<Result<std::collections::HashSet<_>, _>>()?;
    let ids: std::collections::HashSet<i64> = requested.into_iter().filter(|id| permitted.contains(id)).collect();
    if ids.is_empty() {
        return Ok(Json(
            serde_json::json!({"success": true, "seconds": {}, "duty_hours": {}}),
        ));
    }
    let enabled: bool = db::query!("SELECT coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
        .select_one().await?.expect("API controls").try_get("enabled")?;
    if !enabled {
        return Ok(Json(serde_json::json!({ "success": false })));
    }
    Ok(Json(
        crate::integrations::duty_hours::unit_totals(&unit, &from, &to, &ids).await,
    ))
}

pub async fn review_detail(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    laravel::prelude::Query(filters): laravel::prelude::Query<AuditFilters>,
) -> laravel::Result<Json<serde_json::Value>> {
    use serde_json::json;

    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let (unit, _) = audit_unit(&user, filters.unit.as_deref(), &session, false).await?;
    let missing = || {
        Json(json!({
            "ok": false,
            "message": "Detail audit tidak ditemukan untuk medis dan tanggal tersebut."
        }))
    };
    let (Some(day), Some(source_medic)) = (filters.focus_date, filters.focus_medic) else {
        return Ok(missing());
    };
    if source_medic <= 0 {
        return Ok(missing());
    }
    let from = filters.from.as_deref().unwrap_or(&day);
    let to = filters.to.as_deref().unwrap_or(&day);
    if from > day.as_str() || to < day.as_str() {
        return Ok(missing());
    }
    let linked = db::query!("SELECT min(local_medic_id) AS medic, count(DISTINCT local_medic_id) AS matches FROM ems2_pharmacy_audit_sales WHERE coalesce(unit_code,'roxwood')={unit} AND source_medic_id={source_medic}")
        .select_one().await?.expect("aggregate result");
    let count: i64 = linked.try_get("matches")?;
    if count > 1 {
        return Ok(missing());
    }
    let medic = linked.try_get::<Option<i32>>("medic")?.unwrap_or(-source_medic);
    let rows = rankings(&unit, from, to, true).await?;
    let Some(row) = rows.iter().find(|r| r.day == day && r.medic == medic) else {
        return Ok(missing());
    };
    let (level_label, level_class) = match row.level {
        3 => ("Sangat Janggal", "badge-danger"),
        2 => ("Perlu Verifikasi", "badge-warning"),
        _ => ("Perlu Monitor", "badge-info"),
    };
    let date_label = |value: &str, format: &str| {
        chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
            .map(|date| date.format(format).to_string())
            .unwrap_or_else(|_| "-".into())
    };
    let day_label = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
        .map(|date| date.format("%d %b %Y").to_string())
        .unwrap_or_else(|_| day.clone());
    let details: Vec<_> = transactions_for(&unit, medic, &day, true).await?.into_iter().map(|t| {
        let formatted = format!("${}", format_money(t.price as i64));
        json!({
            "created_at_label": date_label(&t.time, "%d %b %Y %H:%M"),
            "prev_created_at_label": t.previous_time.as_deref().map(|v| date_label(v, "%H:%M:%S")).unwrap_or_else(|| "-".into()),
            "consumer_name": t.consumer, "prev_consumer": t.previous_consumer.as_deref().unwrap_or("-"),
            "medic_name": row.name, "package_name": t.package,
            "prev_package": t.previous_package.as_deref().unwrap_or("-"),
            "price_label": formatted, "diff_sec": t.gap_seconds.unwrap_or(0), "reason_label": t.reason
        })
    }).collect();
    Ok(Json(json!({
        "ok": true,
        "focus": {
            "audit_date": day, "audit_date_label": day_label, "medic_user_id": source_medic,
            "medic_name": row.name, "level_label": level_label, "level_class": level_class,
            "anomaly_score": row.score, "suspicious_tx_count": row.suspicious,
            "estimated_loss_amount": 0, "estimated_loss_label": "$0",
            "batch_event_count": row.batches, "same_package_1_5m": row.same_package,
            "diff_consumer_lt10": row.under_ten, "diff_consumer_10_59": row.under_sixty
        },
        "review": {
            "status": row.status.as_deref().unwrap_or("pending"),
            "question_prompt": row.question_prompt.as_deref().unwrap_or(""),
            "medic_statement": row.medic_statement.as_deref().unwrap_or(""),
            "reviewer_notes": row.reviewer_notes.as_deref().unwrap_or("")
        },
        "details": details
    })))
}

pub(super) fn format_money(amount: i64) -> String {
    let digits = amount.to_string();
    let mut result = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            result.push('.');
        }
        result.push(digit);
    }
    result
}
