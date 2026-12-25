use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Query;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct MonitoringFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week",
        "month",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    medic: Option<i32>,
}

#[derive(Serialize)]
struct MedicActivity {
    id: i32,
    name: String,
    position: Option<String>,
    total: i64,
    field: i64,
    emergency: i64,
    standby: i64,
    meeting: i64,
    visit: i64,
    rest: i64,
    other: i64,
    seconds: i64,
    contribution_score: Option<i64>,
}

#[derive(Serialize)]
struct Assignment {
    code: String,
    status: String,
    location: Option<String>,
    coordinate: Option<String>,
    coordination: Option<String>,
    note: Option<String>,
    start: String,
    end: Option<String>,
    seconds: i64,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<MonitoringFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let range = filters.range.unwrap_or_else(|| "today".into());
    if range == "custom" && (filters.from.is_none() || filters.to.is_none()) {
        invalid!(from => "Pilih tanggal awal dan akhir.");
    }
    let from = if range == "custom" { filters.from } else { None };
    let to = if range == "custom" { filters.to } else { None };
    let window = db::query!(r#"WITH clock AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today)
      SELECT coalesce({from}::date, CASE {range} WHEN 'yesterday' THEN today-1 WHEN 'last7' THEN today-6
          WHEN 'week1' THEN date_trunc('week',today)::date-21
          WHEN 'week2' THEN date_trunc('week',today)::date-14
          WHEN 'week3' THEN date_trunc('week',today)::date-7
          WHEN 'week' THEN date_trunc('week',today)::date WHEN 'week4' THEN date_trunc('week',today)::date
          WHEN 'month' THEN date_trunc('month',today)::date WHEN 'month1' THEN date_trunc('month',today)::date ELSE today END)::text AS first,
        coalesce({to}::date, CASE {range}
          WHEN 'yesterday' THEN today-1
          WHEN 'week1' THEN date_trunc('week',today)::date-15
          WHEN 'week2' THEN date_trunc('week',today)::date-8
          WHEN 'week3' THEN date_trunc('week',today)::date-1
          WHEN 'week4' THEN date_trunc('week',today)::date+6
          WHEN 'week' THEN date_trunc('week',today)::date+6
          WHEN 'month1' THEN (date_trunc('month',today)+interval '1 month')::date-1
          WHEN 'month' THEN (date_trunc('month',today)+interval '1 month')::date-1
          ELSE today END)::text AS last FROM clock"#)
      .select_one().await?.unwrap();
    let from: String = window.try_get("first")?;
    let to: String = window.try_get("last")?;
    if from > to {
        invalid!(from => "Tanggal awal harus sebelum tanggal akhir.");
    }
    let rows = db::query!(r#"WITH activity AS (
        SELECT m.medic_user_id AS id,lower(a.status_code) AS code,
          greatest(extract(epoch FROM (coalesce(a.cleared_at,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-a.started_at))::bigint,0) AS seconds
        FROM dispatcher_assignment_members m JOIN dispatcher_assignments a ON a.id=m.assignment_id
        WHERE lower(a.unit_code)=lower({unit}) AND a.started_at >= {from}::date
          AND a.started_at < {to}::date+1
      ), totals AS (SELECT id,count(*) AS total,sum(seconds)::bigint AS seconds,
          count(*) FILTER (WHERE code IN ('field','response','respon','respon_lapangan')) AS field,
          count(*) FILTER (WHERE code IN ('igd','bantu_igd','emergency')) AS emergency,
          count(*) FILTER (WHERE code IN ('standby','standby_resepsionis')) AS standby,
          count(*) FILTER (WHERE code IN ('meeting','rapat')) AS meeting,
          count(*) FILTER (WHERE code IN ('visit','kunjungan')) AS visit,
          count(*) FILTER (WHERE code IN ('rest','istirahat','10-7','10_7','off_duty')) AS rest,
          count(*) FILTER (WHERE code IN ('lainnya','other')) AS other
        FROM activity GROUP BY id)
      SELECT u.id,u.full_name,u.position,coalesce(t.total,0)::bigint AS total,
        coalesce(t.field,0)::bigint AS field,coalesce(t.emergency,0)::bigint AS emergency,
        coalesce(t.standby,0)::bigint AS standby,coalesce(t.meeting,0)::bigint AS meeting,
        coalesce(t.visit,0)::bigint AS visit,coalesce(t.rest,0)::bigint AS rest,
        coalesce(t.other,0)::bigint AS other,
        coalesce(t.seconds,0)::bigint AS seconds,
        CASE WHEN coalesce(t.total,0)=0 THEN NULL
             ELSE round(100.0 * (t.field+t.emergency+t.standby) / t.total)::bigint END AS contribution_score
      FROM user_rh u LEFT JOIN totals t ON t.id=u.id
      WHERE lower(coalesce(u.unit_code,'roxwood'))=lower({unit}) AND u.is_active=1 AND lower(u.division)='medis'
      ORDER BY lower(u.full_name),u.id"#).select().await?.into_iter()
      .map(|r| -> laravel::Result<MedicActivity> { Ok(MedicActivity {
        id:r.try_get("id")?,name:r.try_get("full_name")?,position:r.try_get("position")?,
        total:r.try_get("total")?,field:r.try_get("field")?,emergency:r.try_get("emergency")?,
        standby:r.try_get("standby")?,meeting:r.try_get("meeting")?,visit:r.try_get("visit")?,
        rest:r.try_get("rest")?,other:r.try_get("other")?,seconds:r.try_get("seconds")?,
        contribution_score:r.try_get("contribution_score")? })
      }).collect::<laravel::Result<Vec<_>>>()?;
    let mut history = Vec::new();
    if let Some(id) = filters.medic {
        history = db::query!(r#"SELECT a.assignment_code AS code,a.status_code,a.status_label_custom,
        a.location_name,a.coordinate,a.koordinasi_note,a.note,
        to_char(a.started_at,'DD Mon YYYY HH24:MI') AS start,to_char(a.cleared_at,'DD Mon YYYY HH24:MI') AS finish,
        greatest(extract(epoch FROM (coalesce(a.cleared_at,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-a.started_at))::bigint,0) AS seconds
        FROM dispatcher_assignments a JOIN dispatcher_assignment_members m ON m.assignment_id=a.id
        JOIN user_rh u ON u.id=m.medic_user_id AND u.is_active=1 AND lower(u.division)='medis'
        WHERE lower(a.unit_code)=lower({unit}) AND m.medic_user_id={id}
          AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
          AND a.started_at >= {from}::date AND a.started_at < {to}::date+1
        ORDER BY a.started_at DESC,a.id DESC"#).select().await?.into_iter()
        .map(|r| -> laravel::Result<Assignment> {
          let code: String = r.try_get("status_code")?;
          let custom: Option<String> = r.try_get("status_label_custom")?;
          let status = super::dispatcher::status_label(super::dispatcher::canonical_status(&code), custom.as_deref()).to_owned();
          Ok(Assignment { code:r.try_get("code")?,status,
          location:r.try_get("location_name")?,coordinate:r.try_get("coordinate")?,coordination:r.try_get("koordinasi_note")?,note:r.try_get("note")?,start:r.try_get("start")?,
          end:r.try_get("finish")?,seconds:r.try_get("seconds")? }) }).collect::<laravel::Result<Vec<_>>>()?;
    }
    Ok(inertia::render(
        "DispatcherMonitoring",
        props! { rows, history, range, from, to, unit, can_choose_unit, medic => filters.medic },
    ))
}
