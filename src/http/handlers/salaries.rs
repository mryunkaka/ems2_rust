use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, Params, Query, Redirect, StatusCode, Valid};
use laravel::session::Session;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

use crate::integrations::duty_hours;
use crate::models::UserRh;

#[laravel::query]
pub struct SalaryFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    own_pharmacy: Option<bool>,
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
}

#[laravel::input]
#[validate(authenticated)]
pub struct PaymentInput {
    #[validate(required, one_of("direct", "titip"))]
    method: String,
    #[validate(min_value(1))]
    proxy_user_id: Option<i32>,
    source: Option<bool>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::query]
pub struct SalaryUnit {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPayment {
    salary_id: Option<i32>,
    id: Option<i32>,
    pay_method: Option<String>,
    titip_to: Option<i32>,
}

pub async fn legacy_payment(
    session: Session,
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyPayment>,
) -> laravel::Result<laravel::http::Response> {
    authorize(&user).await?;
    let error = |status: StatusCode, message: &str| {
        (status, Json(json!({"success": false, "message": message}))).into_response()
    };
    if user.role.trim().eq_ignore_ascii_case("staff") {
        return Ok(error(StatusCode::FORBIDDEN, "Akses ditolak."));
    }
    let id = form.salary_id.or(form.id).unwrap_or(0);
    let method = form.pay_method.as_deref().unwrap_or("direct");
    let proxy = form.titip_to.filter(|id| *id > 0);
    if id <= 0 || !matches!(method, "direct" | "titip") || (method == "titip") != proxy.is_some() {
        return Ok(error(StatusCode::UNPROCESSABLE_ENTITY, "Data pembayaran tidak valid."));
    }
    let (unit, _) = salary_unit(&user, None, &session, false).await?;
    let source = legacy_salary_source(id, &unit).await?;
    match record_payment(user.id as i32, id, &unit, method, proxy, source).await? {
        0 => Ok(error(StatusCode::NOT_FOUND, "Gaji tidak ditemukan atau sudah dibayar.")),
        1 => Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Penerima titipan tidak ditemukan pada unit ini.",
        )),
        3 => Ok(error(
            StatusCode::CONFLICT,
            "Identitas atau nominal gaji perlu diperiksa sebelum pembayaran.",
        )),
        _ => {
            let name = if source {
                db::query!("SELECT medic_name FROM ems2_current_salary_snapshots WHERE source_id={id}")
                    .select_one()
                    .await?
                    .or_abort(404)?
                    .try_get::<String>("medic_name")?
            } else {
                db::query!("SELECT medic_name FROM salary WHERE id={id}")
                    .select_one()
                    .await?
                    .or_abort(404)?
                    .try_get::<String>("medic_name")?
            };
            let message = if let Some(proxy) = proxy {
                let recipient = db::query!("SELECT full_name FROM user_rh WHERE id={proxy}")
                    .select_one()
                    .await?
                    .expect("payment recipient")
                    .try_get::<String>("full_name")?;
                format!("Gaji berhasil dititipkan ke {recipient}")
            } else {
                format!("Gaji berhasil dibayarkan langsung ke {name}")
            };
            Ok(Json(json!({"success": true, "message": message})).into_response())
        }
    }
}

pub async fn legacy_action(
    session: Session,
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyPayment>,
) -> laravel::Result<Redirect> {
    authorize(&user).await?;
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let id = form.id.filter(|id| *id > 0).or_abort(404)?;
    let (unit, _) = salary_unit(&user, None, &session, false).await?;
    let source = legacy_salary_source(id, &unit).await?;
    if record_payment(user.id as i32, id, &unit, "direct", None, source).await? != 2 {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/salaries").with("status", "Pembayaran gaji berhasil dicatat."))
}

async fn legacy_salary_source(id: i32, unit: &str) -> laravel::Result<bool> {
    let snapshot = db::query!("SELECT unit_code,source_present FROM ems2_salary_snapshots WHERE source_id={id}")
        .select_one()
        .await?;
    let Some(snapshot) = snapshot else { return Ok(false) };
    if !snapshot.try_get::<bool>("source_present")? {
        laravel::abort!(404);
    }
    let source_unit: Option<String> = snapshot.try_get("unit_code")?;
    if !source_unit
        .as_deref()
        .is_some_and(|value| value.eq_ignore_ascii_case(unit))
    {
        laravel::abort!(404);
    }
    Ok(true)
}

async fn salary_unit(
    user: &UserRh,
    requested: Option<&str>,
    session: &Session,
    remember: bool,
) -> laravel::Result<(String, bool)> {
    let id = user.id as i32;
    let all = db::query!("SELECT COALESCE(can_view_all_units,0) AS allowed FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get::<i16>("allowed")?
        == 1;
    let own = user.unit_code.as_deref().unwrap_or("roxwood");
    if !all && requested.is_some_and(|unit| !unit.eq_ignore_ascii_case(own)) {
        laravel::abort!(403);
    }
    crate::http::unit_scope::selected_in_session(user, requested, session, remember).await
}

#[derive(Serialize)]
struct Salary {
    source: bool,
    id: i32,
    medic_id: Option<i32>,
    name: String,
    position: Option<String>,
    start: String,
    end: String,
    transactions: i32,
    items: i32,
    revenue: i32,
    bonus: i32,
    status: String,
    paid_by: Option<String>,
    paid_at: Option<String>,
    archive_paid_recorded: bool,
}

#[derive(Serialize)]
struct Recipient {
    position: String,
    batch: Option<i32>,
    id: i32,
    name: String,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<SalaryFilters>,
    session: Session,
) -> laravel::Result<Page> {
    authorize(&user).await?;
    let is_staff = user.role.trim().eq_ignore_ascii_case("staff");
    let can_generate = can_generate(&user);
    let can_pay = !is_staff;
    let can_view_own_pharmacy_salary = is_pharmacy_manager(&user);
    let actor = user.id as i32;
    let own_pharmacy_only = filters.own_pharmacy == Some(true);
    let personal_only = own_pharmacy_only || is_staff;
    if own_pharmacy_only && !can_view_own_pharmacy_salary {
        laravel::abort!(403);
    }
    let range = filters.range.unwrap_or_else(|| "week3".to_owned());
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let (start, finish) =
        super::date_ranges::calendar_period(&range, filters.from.as_deref(), filters.to.as_deref()).await?;
    let (unit, can_choose_unit) = salary_unit(&user, filters.unit.as_deref(), &session, true).await?;
    let rows = db::query!(
        r#"WITH effective AS MATERIALIZED (SELECT * FROM effective_salary), salary_data AS (
       SELECT false AS source,l.id,l.medic_user_id,l.medic_name,l.medic_jabatan,l.period_start,l.period_end,l.total_transaksi,l.total_item,
         l.total_rupiah,l.bonus_40,CASE WHEN EXISTS (SELECT 1 FROM effective d WHERE d.id<>l.id
           AND d.period_start=l.period_start AND d.period_end=l.period_end
           AND LOWER(COALESCE(d.unit_code,'roxwood'))=LOWER(COALESCE(l.unit_code,'roxwood'))
           AND (d.medic_user_id=l.medic_user_id OR (d.medic_user_id IS NULL AND l.medic_user_id IS NULL
             AND d.medic_name=l.medic_name))) THEN 'review'
           WHEN EXISTS (SELECT 1 FROM ems2_current_salary_snapshots s
           WHERE s.medic_name=l.medic_name AND s.period_start=l.period_start AND s.period_end=l.period_end
           AND LOWER(s.unit_code)=LOWER(COALESCE(l.unit_code,'roxwood'))
           AND ((s.medic_user_id IS NULL)<>(l.medic_user_id IS NULL)
             OR (s.medic_user_id IS NULL AND l.medic_user_id IS NULL
               AND (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)
                 IS DISTINCT FROM (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40)))) THEN 'review'
           WHEN r.status='paid' AND r.bonus_40<>l.bonus_40 THEN 'review'
           WHEN l.status='paid' AND r.status='pending' AND NOT EXISTS
             (SELECT 1 FROM salary_payment_audits a WHERE a.salary_id=l.id AND a.amount=l.bonus_40) THEN 'review'
           WHEN r.status='paid' THEN 'paid' ELSE l.status END AS status,
         CASE WHEN l.status<>'paid' AND r.status='paid' THEN r.paid_by ELSE l.paid_by END AS paid_by,
         CASE WHEN l.status<>'paid' AND r.status='paid' THEN r.paid_at ELSE l.paid_at END AS paid_at,l.unit_code
       FROM effective l LEFT JOIN LATERAL (
         SELECT status,paid_by,paid_at,bonus_40 FROM ems2_current_salary_snapshots s
         WHERE (s.medic_user_id=l.medic_user_id OR
           (s.medic_user_id IS NULL AND l.medic_user_id IS NULL AND s.medic_name=l.medic_name
             AND (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)
                 IS NOT DISTINCT FROM (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40))) AND s.period_start=l.period_start AND s.period_end=l.period_end
           AND LOWER(s.unit_code)=LOWER(COALESCE(l.unit_code,'roxwood'))
         ORDER BY (s.status='paid') DESC,s.source_id LIMIT 1
       ) r ON true
       UNION ALL SELECT true,s.source_id,s.medic_user_id,s.medic_name,s.medic_jabatan,s.period_start,s.period_end,s.total_transaksi,
         s.total_item,s.total_rupiah,s.bonus_40,
         s.status,s.paid_by,s.paid_at,s.unit_code
       FROM ems2_current_salary_snapshots s
       WHERE NOT EXISTS (
         SELECT 1 FROM effective l WHERE l.period_start=s.period_start AND l.period_end=s.period_end
           AND LOWER(COALESCE(l.unit_code,'roxwood'))=LOWER(s.unit_code)
           AND (l.medic_user_id=s.medic_user_id OR
                ((l.medic_user_id IS NULL OR s.medic_user_id IS NULL) AND l.medic_name=s.medic_name))
       )
       ) SELECT s.source,s.id, s.medic_user_id AS medic_id, s.medic_name, s.medic_jabatan, s.period_start::text AS start, s.period_end::text AS finish,
       s.total_transaksi, s.total_item, s.total_rupiah, s.bonus_40, s.status, s.paid_by,
       TO_CHAR(s.paid_at,'YYYY-MM-DD HH24:MI') AS paid_at,
       EXISTS (SELECT 1 FROM salary_archive_evidence a JOIN salary l ON l.id=a.salary_id
         WHERE (CASE WHEN s.source THEN a.source_id ELSE a.salary_id END)=s.id
           AND l.status='paid' AND l.medic_name=a.medic_name AND l.unit_code IS NOT DISTINCT FROM a.unit_code
           AND l.period_start=a.period_start AND l.period_end=a.period_end AND l.bonus_40=a.amount
           AND l.paid_at=a.paid_at AND l.paid_by=a.paid_by
           AND s.medic_name=a.medic_name AND s.period_start=a.period_start
           AND s.period_end=a.period_end AND s.bonus_40=a.amount) AS archive_paid_recorded
       FROM salary_data s
       WHERE (LOWER(s.unit_code) = LOWER({unit}) OR (NOT s.source AND s.unit_code IS NULL AND LOWER({unit})='roxwood'))
         AND CASE WHEN {personal_only} THEN (
                    s.medic_user_id={actor} OR (s.medic_user_id IS NULL
                      AND LOWER(BTRIM(s.medic_name))=LOWER(BTRIM({user.full_name}))
                      AND NOT EXISTS (SELECT 1 FROM user_rh u WHERE u.id<>{actor}
                        AND LOWER(BTRIM(u.full_name))=LOWER(BTRIM({user.full_name}))
                        AND LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER({unit})))
                  ) ELSE s.period_end BETWEEN {start}::date AND {finish}::date END
       ORDER BY s.period_end DESC, s.medic_name, s.id"# 
    ).select().await?;
    let salaries = rows
        .into_iter()
        .map(|r| -> laravel::Result<Salary> {
            Ok(Salary {
                source: r.try_get("source")?,
                id: r.try_get("id")?,
                medic_id: r.try_get("medic_id")?,
                name: r.try_get("medic_name")?,
                position: r.try_get("medic_jabatan")?,
                start: r.try_get("start")?,
                end: r.try_get("finish")?,
                transactions: r.try_get("total_transaksi")?,
                items: r.try_get("total_item")?,
                revenue: r.try_get("total_rupiah")?,
                bonus: r.try_get("bonus_40")?,
                status: r.try_get("status")?,
                paid_by: r.try_get("paid_by")?,
                paid_at: r.try_get("paid_at")?,
                archive_paid_recorded: r.try_get("archive_paid_recorded")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let summary = if is_staff {
        None
    } else {
        let summary = SalarySummary {
            medics: salaries
                .iter()
                .map(|s| (s.medic_id, s.medic_id.is_none().then_some(&s.name)))
                .collect::<std::collections::HashSet<_>>()
                .len() as i64,
            transactions: salaries.iter().map(|s| i64::from(s.transactions)).sum(),
            items: salaries.iter().map(|s| i64::from(s.items)).sum(),
            revenue: salaries.iter().map(|s| i64::from(s.revenue)).sum(),
            bonus: salaries.iter().map(|s| i64::from(s.bonus)).sum(),
            paid: salaries
                .iter()
                .filter(|s| s.status == "paid")
                .map(|s| i64::from(s.bonus))
                .sum(),
        };
        Some(summary)
    };
    let recipients = if can_pay {
        db::query!(
            r#"SELECT id, full_name, position, batch FROM user_rh WHERE is_active = 1 AND is_verified = 1
      AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit}) ORDER BY full_name"#
        )
        .select()
        .await?
        .into_iter()
        .map(|r| -> laravel::Result<Recipient> {
            Ok(Recipient {
                position: super::staff_search::position_label(r.try_get::<Option<String>>("position")?.as_deref()),
                batch: r.try_get("batch")?,
                id: r.try_get("id")?,
                name: r.try_get("full_name")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let mdt_reviews = db::query!(
        r#"SELECT s.id::bigint AS sale_id, s.consumer_name AS citizen,
                  s.medic_name AS medic, to_char(s.created_at,'DD Mon YYYY HH24:MI') AS sold,
                  s.mdt_reported_name AS reported, NULLIF(BTRIM(p.name),'') AS current_name
           FROM sales s LEFT JOIN consumer_profiles p ON p.citizen_id=s.consumer_name
           WHERE s.mdt_review AND lower(coalesce(s.unit_code,'roxwood'))={unit}
             AND s.created_at >= {start}::date AND s.created_at < {finish}::date + 1
             AND (NOT {is_staff} OR s.medic_user_id={actor})
           ORDER BY s.created_at DESC, s.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(json!({
            "id":row.try_get::<i64>("sale_id")?,
            "citizen":row.try_get::<String>("citizen")?,
            "medic":row.try_get::<String>("medic")?,
            "sold":row.try_get::<String>("sold")?,
            "reported":row.try_get::<Option<String>>("reported")?,
            "current_name":row.try_get::<Option<String>>("current_name")?,
        }))
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "Salaries",
        props! { mdt_reviews, salaries, recipients, range, start, finish, unit, can_choose_unit, summary, can_generate, can_pay, can_view_own_pharmacy_salary },
    ))
}

#[derive(Serialize)]
struct SalarySummary {
    medics: i64,
    transactions: i64,
    items: i64,
    revenue: i64,
    bonus: i64,
    paid: i64,
}

#[derive(Serialize)]
struct WeeklyPayrollTotals {
    medics: i64,
    transactions: i64,
    items: i64,
    revenue: i64,
    bonus: i64,
}

pub async fn summary(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<SalaryFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let mut range = filters.range.unwrap_or_else(|| "week4".to_owned());
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    if range.is_empty() {
        range = "week4".to_owned();
    }
    let (start, finish) =
        super::date_ranges::calendar_period(&range, filters.from.as_deref(), filters.to.as_deref()).await?;
    let (unit, can_choose_unit) = salary_unit(&user, filters.unit.as_deref(), &session, true).await?;
    let totals = db::query!(
        r#"WITH payroll AS (
        SELECT medic_name,total_transaksi,total_item,total_rupiah,bonus_40,period_end,unit_code
        FROM ems2_current_salary_snapshots
        UNION ALL
        SELECT l.medic_name,l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40,l.period_end,l.unit_code
        FROM effective_salary l WHERE NOT EXISTS (
          SELECT 1 FROM ems2_current_salary_snapshots s
          WHERE lower(coalesce(l.unit_code,'roxwood'))=lower(s.unit_code)
            AND l.period_start=s.period_start AND l.period_end=s.period_end
            AND lower(trim(l.medic_name))=lower(trim(s.medic_name))
        )
      ) SELECT count(DISTINCT medic_name)::bigint AS medics,
        coalesce(sum(total_transaksi),0)::bigint AS transactions,
        coalesce(sum(total_item),0)::bigint AS items,
        coalesce(sum(total_rupiah),0)::bigint AS revenue,
        coalesce(sum(bonus_40),0)::bigint AS bonus
      FROM payroll WHERE period_end BETWEEN {start}::date AND {finish}::date
        AND lower(coalesce(unit_code,'roxwood'))=lower({unit})"#
    )
    .select_one()
    .await?
    .expect("weekly payroll totals");
    let totals = WeeklyPayrollTotals {
        medics: totals.try_get("medics")?,
        transactions: totals.try_get("transactions")?,
        items: totals.try_get("items")?,
        revenue: totals.try_get("revenue")?,
        bonus: totals.try_get("bonus")?,
    };
    Ok(inertia::render(
        "PayrollSummary",
        props! { totals, range, start, finish, unit, can_choose_unit },
    ))
}

fn can_generate(user: &UserRh) -> bool {
    matches!(
        user.role.trim().to_ascii_lowercase().as_str(),
        "director" | "vice director"
    )
}

fn is_pharmacy_manager(user: &UserRh) -> bool {
    crate::http::middleware::dashboard_access::manager_plus(&user.role)
        && user.unit_code.as_deref().unwrap_or("roxwood").eq_ignore_ascii_case("roxwood")
}

async fn authorize(user: &UserRh) -> laravel::Result<()> {
    let id = user.id as i32;
    let row =
        db::query!("SELECT position, division, COALESCE(can_view_all_units,0) AS all_units FROM user_rh WHERE id={id}")
            .select_one()
            .await?
            .expect("authenticated user");
    let position: Option<String> = row.try_get("position")?;
    if super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default()) == "trainee" {
        laravel::abort!(403);
    }
    Ok(())
}

pub async fn duty(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<SalaryFilters>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    authorize(&user).await?;
    let range = filters.range.as_deref().unwrap_or_else(|| {
        if filters.from.is_some() || filters.to.is_some() {
            "custom"
        } else {
            "week4"
        }
    });
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        laravel::abort!(422);
    }
    let (start, finish) =
        super::date_ranges::calendar_period(range, filters.from.as_deref(), filters.to.as_deref()).await?;
    let (unit, _) = salary_unit(&user, filters.unit.as_deref(), &session, false).await?;
    let actor = user.id as i32;
    let is_staff = user.role.trim().eq_ignore_ascii_case("staff");
    let rows = db::query!(
        r#"WITH salary_data AS (
        SELECT medic_user_id,period_end,unit_code FROM effective_salary
        UNION ALL SELECT medic_user_id,period_end,unit_code FROM ems2_current_salary_snapshots WHERE unit_code IS NOT NULL
      ) SELECT DISTINCT medic_user_id FROM salary_data
      WHERE (LOWER(unit_code)=LOWER({unit}) OR (unit_code IS NULL AND LOWER({unit})='roxwood'))
      AND (({is_staff} AND medic_user_id={actor}) OR
           (NOT {is_staff} AND period_end BETWEEN {start}::date AND {finish}::date))
      AND medic_user_id IS NOT NULL"#
    )
    .select()
    .await?;
    let allowed = rows
        .iter()
        .map(|r| r.try_get::<i32>("medic_user_id").map(i64::from))
        .collect::<Result<std::collections::HashSet<_>, _>>()?;
    let enabled: bool = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
        .select_one().await?.expect("API controls").try_get("enabled")?;
    if !enabled {
        return Ok(Json(serde_json::json!({ "success": false })));
    }
    Ok(Json(duty_hours::unit_totals(&unit, &start, &finish, &allowed).await))
}

pub async fn generate(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<SalaryUnit>,
    session: Session,
) -> laravel::Result<Redirect> {
    authorize(&user).await?;
    if !can_generate(&user) {
        laravel::abort!(403);
    }
    let (unit, _) = salary_unit(&user, query.unit.as_deref(), &session, false).await?;
    let count = crate::actions::salaries::generate_missing_weeks(&unit).await?;
    Ok(Redirect::to(&format!("/dashboard/salaries?range=week3&unit={unit}"))
        .with("status", format!("Generate selesai. {count} periode baru dibuat.")))
}

pub async fn pay(
    session: Session,
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<PaymentInput>,
) -> laravel::Result<Redirect> {
    authorize(&user).await?;
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    if (form.method == "titip") != form.proxy_user_id.is_some() {
        invalid!(proxy_user_id => "Pilih penerima titipan untuk metode titip.");
    }
    let (unit, _) = salary_unit(&user, form.unit.as_deref(), &session, false).await?;
    let outcome = record_payment(
        user.id as i32,
        id,
        &unit,
        &form.method,
        form.proxy_user_id,
        form.source.unwrap_or(false),
    )
    .await?;
    if outcome == 0 {
        laravel::abort!(404);
    }
    if outcome == 1 {
        invalid!(proxy_user_id => "Penerima titipan tidak ditemukan pada unit ini.");
    }
    if outcome == 3 {
        invalid!(source => "Identitas atau nominal gaji perlu diperiksa sebelum pembayaran.");
    }
    Ok(Redirect::back().with("status", "Pembayaran gaji berhasil dicatat."))
}

async fn record_payment(
    actor: i32,
    id: i32,
    unit: &str,
    method: &str,
    proxy: Option<i32>,
    source: bool,
) -> laravel::Result<i32> {
    let source_id = source.then_some(id);
    let outcome =
        db::transaction(async |tx| {
            if let Some(proxy_id) = proxy {
                let recipient = db::query!(
                    tx,
                    r#"SELECT id FROM user_rh WHERE id = {proxy_id} AND is_active = 1
                      AND is_verified = 1 AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})"#
                ).select_one().await?;
                if recipient.is_none() { return Ok(1); }
            }
            let id =
                if source {
                    let recorded = db::query!(tx, "SELECT id FROM salary_payment_audits WHERE ems2_source_id={source_id}::integer")
                        .select_one().await?;
                    if recorded.is_some() { return Ok(0); }
                    let snapshot = db::query!(
                        tx,
                        r#"SELECT medic_name, period_start::text AS start, period_end::text AS finish, bonus_40, status
                   FROM ems2_current_salary_snapshots WHERE source_id={id} AND LOWER(unit_code)=LOWER({unit}) FOR UPDATE"#
                    )
                    .select_one()
                    .await?;
                    let Some(snapshot) = snapshot else { return Ok(0) };
                    let status: String = snapshot.try_get("status")?;
                    if status != "pending" {
                        return Ok(0);
                    }
                    let name: String = snapshot.try_get("medic_name")?;
                    let start: String = snapshot.try_get("start")?;
                    let finish: String = snapshot.try_get("finish")?;
                    let amount: i32 = snapshot.try_get("bonus_40")?;
                    let key = format!("salary-source:{unit}:{start}:{finish}:{name}");
                    db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({key},0))")
                        .statement()
                        .await?;
                    let matches = db::query!(
                        tx,
                        r#"SELECT l.id, l.bonus_40, l.status FROM salary l
                   JOIN ems2_current_salary_snapshots s ON s.source_id={id}
                   WHERE l.period_start=s.period_start AND l.period_end=s.period_end
                   AND LOWER(COALESCE(l.unit_code,'roxwood'))=LOWER({unit})
                   AND (l.medic_user_id=s.medic_user_id OR
                     (l.medic_user_id IS NULL AND s.medic_user_id IS NULL AND l.medic_name=s.medic_name
                     AND (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40)
                         IS NOT DISTINCT FROM (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)))
                   AND NOT EXISTS (SELECT 1 FROM salary_duplicate_links d WHERE d.salary_id=l.id AND d.canonical_id<>l.id)
                   FOR UPDATE OF l"#
                    )
                    .select()
                    .await?;
                    if matches.len() > 1 {
                        return Ok(3);
                    }
                    if let Some(local) = matches.first() {
                        let status: String = local.try_get("status")?;
                        let local_amount: i32 = local.try_get("bonus_40")?;
                        if status != "pending" {
                            return Ok(0);
                        }
                        if local_amount != amount {
                            return Ok(3);
                        }
                        local.try_get::<i32>("id")?
                    } else {
                        let collision = db::query!(
                            tx,
                            r#"SELECT EXISTS (SELECT 1 FROM salary WHERE medic_name={name}
                            AND period_start={start}::date AND period_end={finish}::date
                            AND LOWER(COALESCE(unit_code,'roxwood'))=LOWER({unit})) AS collision"#
                        )
                        .select_one()
                        .await?
                        .expect("salary collision")
                        .try_get::<bool>("collision")?;
                        if collision {
                            return Ok(3);
                        }
                        let inserted = db::query!(
                    tx,
                    r#"INSERT INTO salary (medic_name,medic_user_id,medic_jabatan,unit_code,period_start,period_end,
                       total_transaksi,total_item,total_rupiah,bonus_40,status)
                       SELECT medic_name,medic_user_id,medic_jabatan,unit_code,period_start,period_end,
                         total_transaksi,total_item,total_rupiah,bonus_40,'pending'
                       FROM ems2_current_salary_snapshots WHERE source_id={id} RETURNING id"#
                ).select_one().await?.expect("inserted salary");
                        inserted.try_get::<i32>("id")?
                    }
                } else {
                    id
                };
            let row = db::query!(
                tx,
                r#"SELECT id, medic_user_id, bonus_40 FROM salary
          WHERE id = {id} AND status = 'pending' AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})
          FOR UPDATE"#
            )
            .select_one()
            .await?;
            let Some(row) = row else {
                return Ok(0);
            };
            let shadow = db::query!(
                tx,
                "SELECT EXISTS (SELECT 1 FROM salary_duplicate_links WHERE salary_id={id} AND canonical_id<>{id}) AS shadow"
            )
            .select_one().await?.expect("salary link").try_get::<bool>("shadow")?;
            if shadow {
                return Ok(3);
            }
            let duplicate = db::query!(
                tx,
                r#"SELECT EXISTS (SELECT 1 FROM salary l JOIN effective_salary d ON d.id<>l.id
                AND d.period_start=l.period_start AND d.period_end=l.period_end
                AND LOWER(COALESCE(d.unit_code,'roxwood'))=LOWER(COALESCE(l.unit_code,'roxwood'))
                AND (d.medic_user_id=l.medic_user_id OR (d.medic_user_id IS NULL AND l.medic_user_id IS NULL
                  AND d.medic_name=l.medic_name)) WHERE l.id={id}) AS duplicate"#
            )
            .select_one()
            .await?
            .expect("salary duplicates")
            .try_get::<bool>("duplicate")?;
            if duplicate {
                return Ok(3);
            }
            let ambiguous = db::query!(
                tx,
                r#"SELECT EXISTS (SELECT 1 FROM salary l JOIN ems2_current_salary_snapshots s
                ON s.medic_name=l.medic_name AND s.period_start=l.period_start AND s.period_end=l.period_end
                AND LOWER(s.unit_code)=LOWER(COALESCE(l.unit_code,'roxwood'))
                WHERE l.id={id} AND ((s.medic_user_id IS NULL)<>(l.medic_user_id IS NULL)
             OR (s.medic_user_id IS NULL AND l.medic_user_id IS NULL
               AND (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)
                 IS DISTINCT FROM (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40)))) AS ambiguous"#
            )
            .select_one()
            .await?
            .expect("salary identity")
            .try_get::<bool>("ambiguous")?;
            if ambiguous {
                return Ok(3);
            }
            let already_paid = db::query!(
                tx,
                r#"SELECT EXISTS (SELECT 1 FROM salary l JOIN ems2_current_salary_snapshots s
               ON (s.medic_user_id=l.medic_user_id OR
           (s.medic_user_id IS NULL AND l.medic_user_id IS NULL AND s.medic_name=l.medic_name
             AND (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)
                 IS NOT DISTINCT FROM (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40))) AND s.period_start=l.period_start AND s.period_end=l.period_end
               AND LOWER(s.unit_code)=LOWER(COALESCE(l.unit_code,'roxwood'))
               WHERE l.id={id} AND s.status='paid') AS paid"#
            )
            .select_one()
            .await?
            .expect("payment status")
            .try_get::<bool>("paid")?;
            if already_paid {
                return Ok(0);
            }
            let amount: i32 = row.try_get("bonus_40")?;
            db::query!(
                tx,
                r#"INSERT INTO salary_payment_audits (salary_id,paid_by_user_id,method,proxy_user_id,amount,paid_at,ems2_source_id)
          VALUES ({id},{actor},{method},{proxy},{amount},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',{source_id})"#
            )
            .statement()
            .await?;
            db::query!(
                tx,
                r#"UPDATE salary SET status = 'paid', paid_by = LEFT(CASE WHEN {proxy}::integer IS NULL
          THEN (SELECT full_name FROM user_rh WHERE id = {actor})
          ELSE 'Titip ke: ' || (SELECT full_name FROM user_rh WHERE id = {proxy}::integer)
            || ' (oleh ' || (SELECT full_name FROM user_rh WHERE id = {actor}) || ')' END,100),
          paid_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id = {id}"#
            )
            .statement()
            .await?;
            Ok(2)
        })
        .await?;
    Ok(outcome)
}
