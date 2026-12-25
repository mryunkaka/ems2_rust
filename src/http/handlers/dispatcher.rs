use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct RosterChange {
    #[validate(required, one_of("add", "remove"))]
    action: String,
    #[validate(required, min_value(1))]
    medic: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AssignmentChange {
    medic: Option<i32>,
    medics: Option<Vec<i32>>,
    #[validate(
        required,
        one_of(
            "field",
            "emergency",
            "standby",
            "off_duty",
            "standby_resepsionis",
            "bantu_igd",
            "meeting",
            "visit",
            "rest",
            "other",
            "respon_lapangan",
            "bantu_igd",
            "rapat",
            "kunjungan",
            "istirahat",
            "lainnya"
        )
    )]
    status: String,
    #[validate(max_length(150))]
    location: Option<String>,
    #[validate(max_length(100))]
    coordinate: Option<String>,
    #[validate(max_length(100))]
    custom_label: Option<String>,
    #[validate(max_length(2000))]
    coordination: Option<String>,
    #[validate(max_length(2000))]
    note: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ClearAssignment {
    #[validate(required, min_value(1))]
    id: i32,
}

#[laravel::query]
pub struct UnitFilter {
    #[validate(one_of("roxwood", "alta"))]
    pub unit: Option<String>,
}

pub(crate) async fn selected_unit(user: &UserRh, requested: Option<&str>) -> laravel::Result<(String, bool)> {
    let id = user.id as i32;
    let row = db::query!("SELECT coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .expect("authenticated user");
    let all = row.try_get::<i16>("all_units")? == 1;
    let own = user.unit_code.as_deref().unwrap_or("roxwood");
    let unit = if all {
        requested.filter(|u| matches!(*u, "roxwood" | "alta")).unwrap_or(own)
    } else {
        own
    };
    Ok((unit.to_owned(), all))
}

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: Option<String>,
    pharmacy: bool,
    assignment: Option<i32>,
    status: Option<String>,
    start: Option<String>,
}

#[laravel::query]
pub struct DispatcherFilters {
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
}

#[derive(Serialize)]
struct Assignment {
    id: i32,
    code: String,
    status: String,
    members: String,
    location: Option<String>,
    coordinate: Option<String>,
    note: Option<String>,
    coordination: Option<String>,
    start: String,
    end: Option<String>,
    cleared_by: Option<String>,
    seconds: i64,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<DispatcherFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let supervisors = db::query!(
        "SELECT s.user_id,coalesce(u.full_name,s.user_name_snapshot) AS name FROM dispatcher_supervisors s
         LEFT JOIN user_rh u ON u.id=s.user_id WHERE lower(s.unit_code)=lower({unit}) ORDER BY s.activated_at,s.id"
    )
    .select()
    .await?;
    let mut supervisor_names = Vec::new();
    let mut is_current_supervisor = false;
    for row in supervisors {
        if row.try_get::<i32>("user_id")? == user.id as i32 {
            is_current_supervisor = true;
        }
        if let Some(name) = row.try_get::<Option<String>>("name")? {
            supervisor_names.push(name);
        }
    }
    let can_manage = manager_plus(&user.role);
    let can_delete = director(&user.role);
    let roster = db::query!(
        r#"SELECT u.id,u.full_name,u.position,
      EXISTS(SELECT 1 FROM user_farmasi_status p WHERE p.user_id=u.id AND p.status='online') AS pharmacy,
      a.id AS assignment,coalesce(a.status_label_custom,a.status_code) AS status,a.started_at::text AS start
      FROM dispatcher_roster r JOIN user_rh u ON u.id=r.medic_user_id
      LEFT JOIN LATERAL (SELECT d.id,d.status_label_custom,d.status_code,d.started_at FROM dispatcher_assignments d
        JOIN dispatcher_assignment_members m ON m.assignment_id=d.id WHERE m.medic_user_id=u.id
        AND lower(d.unit_code)=lower({unit}) AND d.status='active' ORDER BY d.started_at DESC LIMIT 1) a ON true
      WHERE lower(r.unit_code)=lower({unit}) AND u.is_active=1 ORDER BY r.added_at,r.id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Medic> {
        Ok(Medic {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            position: r.try_get("position")?,
            pharmacy: r.try_get("pharmacy")?,
            assignment: r.try_get("assignment")?,
            status: r.try_get("status")?,
            start: r.try_get("start")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let candidates = db::query!(
        r#"SELECT u.id,u.full_name,u.position FROM user_rh u WHERE u.is_active=1
      AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
      AND lower(u.division)='medis'
      AND NOT EXISTS(SELECT 1 FROM dispatcher_roster r WHERE r.medic_user_id=u.id AND lower(r.unit_code)=lower({unit}))
      ORDER BY lower(u.full_name)"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Medic> {
        Ok(Medic {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            position: r.try_get("position")?,
            pharmacy: false,
            assignment: None,
            status: None,
            start: None,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let range = filters.range.unwrap_or_else(|| "today".into());
    if range == "custom" && (filters.from.is_none() || filters.to.is_none()) {
        invalid!(from => "Pilih tanggal awal dan akhir.");
    }
    let from = if range == "custom" { filters.from } else { None };
    let to = if range == "custom" { filters.to } else { None };
    if matches!((&from, &to), (Some(first), Some(last)) if first > last) {
        invalid!(from => "Tanggal awal harus sebelum tanggal akhir.");
    }
    let assignments = db::query!(r#"WITH clock AS (
        SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today
      ), bounds AS (
        SELECT coalesce({from}::date, CASE {range} WHEN 'yesterday' THEN today-1
          WHEN 'last7' THEN today-6 WHEN 'week1' THEN date_trunc('week',today)::date-21
          WHEN 'week2' THEN date_trunc('week',today)::date-14 WHEN 'week3' THEN date_trunc('week',today)::date-7
          WHEN 'week4' THEN date_trunc('week',today)::date WHEN 'week' THEN date_trunc('week',today)::date
          WHEN 'month' THEN date_trunc('month',today)::date WHEN 'month1' THEN date_trunc('month',today)::date ELSE today END) AS first,
          coalesce({to}::date, CASE {range} WHEN 'yesterday' THEN today-1
          WHEN 'week1' THEN date_trunc('week',today)::date-15 WHEN 'week2' THEN date_trunc('week',today)::date-8
          WHEN 'week3' THEN date_trunc('week',today)::date-1 WHEN 'week4' THEN date_trunc('week',today)::date+6
          WHEN 'week' THEN date_trunc('week',today)::date+6
          WHEN 'month' THEN (date_trunc('month',today)+interval '1 month')::date-1
          WHEN 'month1' THEN (date_trunc('month',today)+interval '1 month')::date-1 ELSE today END) AS last FROM clock
      ), visible AS (
        SELECT id FROM dispatcher_assignments WHERE lower(unit_code)=lower({unit}) AND status='active'
        UNION ALL
        SELECT id FROM (SELECT a.id FROM dispatcher_assignments a CROSS JOIN bounds b
          WHERE lower(a.unit_code)=lower({unit}) AND a.status='cleared'
            AND a.started_at >= b.first AND a.started_at < b.last+1
          ORDER BY a.cleared_at DESC NULLS LAST,a.id DESC LIMIT 300) recent
      )
      SELECT a.id,a.assignment_code,a.status,a.status_code,a.status_label_custom,
        coalesce(m.names,'—') AS members,a.location_name,a.coordinate,a.koordinasi_note,a.note,
        a.started_at::text AS start,a.cleared_at::text AS finish,a.cleared_by_name_snapshot,
        greatest(extract(epoch FROM (coalesce(a.cleared_at,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-a.started_at))::bigint,0) AS seconds
      FROM dispatcher_assignments a JOIN visible v ON v.id=a.id
      LEFT JOIN LATERAL (SELECT string_agg(coalesce(medic_name_snapshot,u.full_name), ', ' ORDER BY m.id) AS names
        FROM dispatcher_assignment_members m LEFT JOIN user_rh u ON u.id=m.medic_user_id WHERE m.assignment_id=a.id) m ON true
      ORDER BY CASE WHEN a.status='active' THEN a.started_at ELSE a.cleared_at END DESC NULLS LAST,a.id DESC"#)
      .select().await?.into_iter().map(|r| -> laravel::Result<(bool, Assignment)> {
        let code: String = r.try_get("status_code")?;
        let custom: Option<String> = r.try_get("status_label_custom")?;
        let label = status_label(canonical_status(&code), custom.as_deref()).to_owned();
        Ok((r.try_get::<String>("status")? == "active", Assignment {
          id:r.try_get("id")?,code:r.try_get("assignment_code")?,status:label,
          members:r.try_get("members")?,location:r.try_get("location_name")?,coordinate:r.try_get("coordinate")?,
          note:r.try_get("note")?,coordination:r.try_get("koordinasi_note")?,start:r.try_get("start")?,end:r.try_get("finish")?,
          cleared_by:r.try_get("cleared_by_name_snapshot")?,seconds:r.try_get("seconds")?
        }))
      }).collect::<laravel::Result<Vec<_>>>()?;
    let (active, history): (Vec<_>, Vec<_>) = assignments.into_iter().partition(|(active, _)| *active);
    let active: Vec<_> = active.into_iter().map(|(_, a)| a).collect();
    let history: Vec<_> = history.into_iter().map(|(_, a)| a).collect();
    Ok(inertia::render(
        "Dispatcher",
        props! { roster,candidates,supervisor_names,active,history,range,from,to,can_manage,can_delete,unit,can_choose_unit,
        is_supervisor => is_current_supervisor },
    ))
}

pub async fn supervisor(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilter>,
) -> laravel::Result<Redirect> {
    supervisor_for(&user, filters).await
}

async fn supervisor_for(user: &UserRh, filters: UnitFilter) -> laravel::Result<Redirect> {
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let id = user.id as i32;
    let result = db::transaction(async |tx| {
      db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)").select_one().await?;
      if !manager_plus(&user.role) { return Ok(false); }
      if is_supervisor(tx,&unit,id).await? {
        db::query!(tx,"DELETE FROM dispatcher_supervisors WHERE lower(unit_code)=lower({unit}) AND user_id={id}").statement().await?;
      } else {
        db::query!(tx,"INSERT INTO dispatcher_supervisors (user_id,unit_code,user_name_snapshot) SELECT id,{unit},full_name FROM user_rh WHERE id={id}").statement().await?;
      }
      Ok(true)
    }).await?;
    if !result {
        laravel::abort!(403);
    }
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}"))
        .with("status", "Status penanggung jawab diperbarui."))
}

pub async fn roster(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilter>,
    Valid(form): Valid<RosterChange>,
) -> laravel::Result<Redirect> {
    roster_for(&user, filters, form).await
}

async fn roster_for(user: &UserRh, filters: UnitFilter, form: RosterChange) -> laravel::Result<Redirect> {
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let actor = user.id as i32;
    let medic = form.medic;
    let result = db::transaction(async |tx| {
      db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)").select_one().await?;
      if !is_supervisor(tx,&unit,actor).await? { return Ok(1); }
      if form.action == "add" {
        let row = db::query!(tx,r#"INSERT INTO dispatcher_roster (medic_user_id,unit_code,medic_name_snapshot,added_by,added_by_name_snapshot)
          SELECT u.id,{unit},u.full_name,{actor},a.full_name FROM user_rh u CROSS JOIN user_rh a
          WHERE u.id={medic} AND a.id={actor} AND u.is_active=1 AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
          AND lower(u.division)='medis'
          AND NOT EXISTS(SELECT 1 FROM dispatcher_roster r WHERE r.medic_user_id=u.id AND lower(r.unit_code)=lower({unit})) RETURNING id"#).select_one().await?;
        if row.is_none() { return Ok(2); }
      } else {
        db::query!(tx,r#"UPDATE dispatcher_assignments SET status='cleared',cleared_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          cleared_by={actor},cleared_by_name_snapshot=(SELECT full_name FROM user_rh WHERE id={actor})
          WHERE status='active' AND lower(unit_code)=lower({unit}) AND id IN
          (SELECT assignment_id FROM dispatcher_assignment_members WHERE medic_user_id={medic})"#).statement().await?;
        db::query!(tx,"DELETE FROM dispatcher_roster WHERE medic_user_id={medic} AND lower(unit_code)=lower({unit})").statement().await?;
      }
      Ok(0)
    }).await?;
    match result {
        1 => {
            laravel::abort!(403);
        }
        2 => invalid!(medic => "Medis tidak tersedia atau sudah berada dalam roster."),
        _ => {}
    }
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}")).with("status", "Roster dispatcher diperbarui."))
}

pub async fn assign(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilter>,
    Valid(form): Valid<AssignmentChange>,
) -> laravel::Result<Redirect> {
    assign_for(&user, filters, form).await
}

async fn assign_for(user: &UserRh, filters: UnitFilter, form: AssignmentChange) -> laravel::Result<Redirect> {
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let actor = user.id as i32;
    let status = canonical_status(&form.status);
    let field = status == "respon_lapangan";
    let other = status == "lainnya";
    let location = form.location.as_deref().and_then(nonempty);
    let coordinate = form.coordinate.as_deref().and_then(nonempty);
    let custom_label = if other {
        form.custom_label.as_deref().and_then(nonempty)
    } else {
        None
    };
    if other && custom_label.is_none_or(|value| value.trim().is_empty()) {
        invalid!(custom_label => "Isi nama status lainnya.");
    }
    if field && coordinate.is_none_or(|value| value.trim().is_empty()) {
        invalid!(coordinate => "Koordinat wajib diisi untuk Respon Lapangan.");
    }
    let mut medics = form.medics.unwrap_or_default();
    if let Some(medic) = form.medic {
        medics.push(medic);
    }
    medics.sort_unstable();
    medics.dedup();
    if medics.is_empty() || medics.len() > 100 || medics.iter().any(|id| *id < 1) {
        invalid!(medics => "Pilih minimal satu medis yang valid.");
    }
    let result = db::transaction(async |tx| {
        db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)").select_one().await?;
        if !is_supervisor(tx,&unit,actor).await? { return Ok(1); }
        let mut members = Vec::new();
        for medic in &medics {
            let available = db::query!(tx,r#"SELECT u.full_name,u.position FROM dispatcher_roster r JOIN user_rh u ON u.id=r.medic_user_id
              WHERE r.medic_user_id={medic} AND lower(r.unit_code)=lower({unit}) AND u.is_active=1
              AND lower(u.division)='medis' AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
              AND NOT EXISTS(SELECT 1 FROM user_farmasi_status p WHERE p.user_id=u.id AND p.status='online')"#).select_one().await?;
            let Some(row) = available else { return Ok(2); };
            members.push((*medic, row.try_get::<String>("full_name")?, position_label(row.try_get::<Option<String>>("position")?.as_deref())));
        }
        for (medic,_,_) in &members {
            db::query!(tx,r#"UPDATE dispatcher_assignments SET status='cleared',cleared_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
              cleared_by={actor},cleared_by_name_snapshot=(SELECT full_name FROM user_rh WHERE id={actor})
              WHERE status='active' AND lower(unit_code)=lower({unit}) AND id IN
              (SELECT assignment_id FROM dispatcher_assignment_members WHERE medic_user_id={medic})"#).statement().await?;
        }
        let coordination = form.coordination.as_deref().and_then(nonempty);
        let note = form.note.as_deref().and_then(nonempty);
        let code = assignment_code(tx).await?;
        let row = db::query!(tx,r#"INSERT INTO dispatcher_assignments
          (assignment_code,status_code,status_label_custom,location_name,coordinate,koordinasi_note,note,unit_code,status,started_at,created_by,created_by_name_snapshot,created_at,updated_at)
          SELECT {code},{status},{custom_label},{location},{coordinate},{coordination},{note},{unit},'active',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            id,full_name,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
            FROM user_rh WHERE id={actor} RETURNING id"#).select_one().await?.unwrap();
        let id:i32 = row.try_get("id")?;
        let names = members.iter().map(|(_,name,_)| name.as_str()).collect::<Vec<_>>().join(", ");
        let mut message = format!("Status dispatcher Anda diubah menjadi \"{}\"",status_label(status, custom_label));
        if let Some(coordinate) = coordinate {
            message.push_str(&format!(" — Koordinat: {coordinate}"));
            if let Some(location) = location { message.push_str(&format!(" ({location})")); }
        }
        if members.len()>1 { message.push_str(&format!(". Rekan bertugas: {names}.")); }
        for (medic,name,position) in members {
            db::query!(tx,r#"INSERT INTO dispatcher_assignment_members (assignment_id,medic_user_id,medic_name_snapshot,medic_jabatan_snapshot,joined_at)
              VALUES ({id},{medic},{name},{position},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
            db::query!(tx,"INSERT INTO user_inbox (user_id,title,message,type,is_read) VALUES ({medic},'Tugas Dispatcher',{message},'dispatcher',0)").statement().await?;
        }
        Ok(0)
    }).await?;
    match result {
        1 => {
            laravel::abort!(403);
        }
        2 => invalid!(medics => "Salah satu medis tidak tersedia, sedang bertugas, atau sedang jaga farmasi."),
        _ => {}
    }
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}")).with("status", "Tugas dispatcher dicatat."))
}

pub async fn clear(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilter>,
    Valid(form): Valid<ClearAssignment>,
) -> laravel::Result<Redirect> {
    clear_for(&user, filters, form).await
}

async fn clear_for(user: &UserRh, filters: UnitFilter, form: ClearAssignment) -> laravel::Result<Redirect> {
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let actor = user.id as i32;
    let result = db::transaction(async |tx| {
      db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)").select_one().await?;
      if !is_supervisor(tx,&unit,actor).await? { return Ok(false); }
      let cleared = db::query!(tx,r#"UPDATE dispatcher_assignments SET status='cleared',cleared_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
        cleared_by={actor},cleared_by_name_snapshot=(SELECT full_name FROM user_rh WHERE id={actor}),
        updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
        WHERE id={form.id} AND lower(unit_code)=lower({unit}) AND status='active' RETURNING id"#).select_one().await?;
      if cleared.is_some() {
        let message = format!("Tugas/status dispatcher Anda telah di-clear oleh {}.",user.full_name);
        db::query!(tx,"INSERT INTO user_inbox (user_id,title,message,type,is_read)
          SELECT medic_user_id,'Tugas Dispatcher Selesai',{message},'dispatcher',0 FROM dispatcher_assignment_members WHERE assignment_id={form.id}").statement().await?;
      }
      Ok(true)
    }).await?;
    if !result {
        laravel::abort!(403);
    }
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}")).with("status", "Tugas dispatcher diselesaikan."))
}

async fn is_supervisor(tx: &mut laravel::db::AnyTransaction<'_>, unit: &str, id: i32) -> laravel::Result<bool> {
    Ok(db::query!(
        tx,
        "SELECT id FROM dispatcher_supervisors WHERE lower(unit_code)=lower({unit}) AND user_id={id} LIMIT 1"
    )
    .select_one()
    .await?
    .is_some())
}

#[derive(Clone)]
struct DispatchMedic {
    id: i32,
    name: String,
    position: Option<String>,
}

fn senior(medic: &DispatchMedic) -> bool {
    let position = medic
        .position
        .as_deref()
        .map(super::promotion_requests::normalize_position);
    matches!(
        position.as_deref(),
        Some("paramedic" | "co_asst" | "general_practitioner" | "specialist")
    )
}

pub(super) fn canonical_status(status: &str) -> &str {
    match status {
        "field" => "respon_lapangan",
        "emergency" => "bantu_igd",
        "standby" => "standby_resepsionis",
        "meeting" => "rapat",
        "visit" => "kunjungan",
        "rest" | "istirahat" => "off_duty",
        "other" => "lainnya",
        _ => status,
    }
}

fn nonempty(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

pub(super) fn status_label<'a>(status: &'a str, custom: Option<&'a str>) -> &'a str {
    match status {
        "off_duty" => "10-7 / Istirahat",
        "rapat" => "Rapat",
        "kunjungan" => "Kunjungan",
        "standby_resepsionis" => "Standby Resepsionis",
        "bantu_igd" => "Bantu IGD",
        "respon_lapangan" => "Respon Lapangan",
        "lainnya" => custom
            .filter(|label| !label.trim().is_empty())
            .map(str::trim)
            .unwrap_or("Lainnya"),
        _ => status,
    }
}

fn position_label(position: Option<&str>) -> String {
    match position.map(super::promotion_requests::normalize_position).as_deref() {
        Some("trainee") => "Trainee".into(),
        Some("paramedic") => "Paramedic".into(),
        Some("co_asst") => "Co. Asst".into(),
        Some("general_practitioner") => "Dokter Umum".into(),
        Some("specialist") => "Dokter Spesialis".into(),
        Some("") | None => "-".into(),
        _ => position.unwrap_or("-").into(),
    }
}

async fn assignment_code(tx: &mut laravel::db::AnyTransaction<'_>) -> laravel::Result<String> {
    loop {
        let row = db::query!(tx, "SELECT 'DSP-' || to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD-HH24MISS') || '-' || upper(substr(replace(gen_random_uuid()::text,'-',''),1,4)) AS code")
            .select_one()
            .await?
            .expect("dispatcher code");
        let code: String = row.try_get("code")?;
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({code}), 7822)")
            .select_one()
            .await?;
        let exists = db::query!(tx, "SELECT id FROM dispatcher_assignments WHERE assignment_code={code}")
            .select_one()
            .await?
            .is_some();
        if !exists {
            return Ok(code);
        }
    }
}

fn dispatch_plan(sorted: Vec<DispatchMedic>) -> (Vec<(&'static str, Vec<DispatchMedic>)>, usize) {
    let total = sorted.len();
    if total == 0 {
        return (Vec::new(), 0);
    }
    let mut igd = match total {
        1 => 0,
        2 => 1,
        _ => ((total as f64 * 0.2).round() as usize).max(1),
    };
    let mut reception = if total <= 2 {
        0
    } else {
        ((total as f64 * 0.15).round() as usize).max(1)
    };
    while igd + reception > total - 1 {
        if reception > 0 {
            reception -= 1;
        } else if igd > 1 {
            igd -= 1;
        } else {
            break;
        }
    }
    let mut stationary: Vec<_> = (0..total)
        .filter(|i| !senior(&sorted[*i]))
        .chain((0..total).filter(|i| senior(&sorted[*i])))
        .collect();
    let picked: Vec<_> = stationary.drain(..reception + igd).collect();
    let mut plan = Vec::new();
    for (n, index) in picked.iter().enumerate() {
        plan.push((
            if n < reception {
                "standby_resepsionis"
            } else {
                "bantu_igd"
            },
            vec![sorted[*index].clone()],
        ));
    }
    let remaining: Vec<_> = sorted
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !picked.contains(i))
        .map(|(_, m)| m)
        .collect();
    let (seniors, trainees): (Vec<_>, Vec<_>) = remaining.into_iter().partition(senior);
    let mut teams: Vec<Vec<DispatchMedic>> = seniors.into_iter().map(|m| vec![m]).collect();
    let mut leftover = Vec::new();
    let mut next = 0;
    for trainee in trainees {
        let found = (0..teams.len())
            .map(|offset| (next + offset) % teams.len())
            .find(|i| teams[*i].len() < 3);
        if let Some(i) = found {
            teams[i].push(trainee);
            next = i + 1;
        } else {
            leftover.push(trainee);
        }
    }
    let unassigned = leftover.len() % 2;
    for pair in leftover.chunks_exact(2) {
        teams.push(pair.to_vec());
    }
    plan.extend(teams.into_iter().map(|team| ("respon_lapangan", team)));
    (plan, unassigned)
}

pub async fn generate(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilter>,
) -> laravel::Result<Redirect> {
    generate_for(&user, filters).await
}

async fn generate_for(user: &UserRh, filters: UnitFilter) -> laravel::Result<Redirect> {
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let actor = user.id as i32;
    let result = db::transaction(async |tx| {
        db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)").select_one().await?;
        if !is_supervisor(tx,&unit,actor).await? { return Ok(None); }
        let rows = db::query!(tx,r#"SELECT u.id,u.full_name,u.position,
          EXISTS(SELECT 1 FROM user_farmasi_status p WHERE p.user_id=u.id AND p.status='online'
            AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})) AS pharmacy_online,
          EXISTS(SELECT 1 FROM dispatcher_assignment_members m JOIN dispatcher_assignments a ON a.id=m.assignment_id
            WHERE m.medic_user_id=u.id AND a.status='active' AND lower(a.unit_code)=lower({unit})
              AND a.status_code IN ('off_duty','istirahat','rest','rapat','meeting','kunjungan','visit','lainnya','other')) AS manual_status,
          (SELECT max(a.started_at) FROM dispatcher_assignment_members m JOIN dispatcher_assignments a ON a.id=m.assignment_id
            WHERE m.medic_user_id=u.id AND lower(a.unit_code)=lower({unit})
              AND a.status_code IN ('respon_lapangan','bantu_igd','standby_resepsionis')) AS last_duty
          FROM dispatcher_roster r JOIN user_rh u ON u.id=r.medic_user_id
          WHERE lower(r.unit_code)=lower({unit}) AND u.is_active=1
          ORDER BY last_duty ASC NULLS FIRST, random()"#).select().await?;
        let roster_count = rows.len();
        let mut eligible = Vec::new();
        let mut excluded_pharmacy = 0usize;
        let mut excluded_manual = 0usize;
        for row in rows {
            if row.try_get::<bool>("pharmacy_online")? {
                excluded_pharmacy += 1;
            } else if row.try_get::<bool>("manual_status")? {
                excluded_manual += 1;
            } else {
                eligible.push(DispatchMedic { id:row.try_get("id")?, name:row.try_get("full_name")?, position:row.try_get("position")? });
            }
        }
        if eligible.is_empty() {
            return Ok(Some((0usize,0usize,0usize,0usize,excluded_pharmacy,excluded_manual,roster_count)));
        }
        let eligible_ids: Vec<i32> = eligible.iter().map(|medic| medic.id).collect();
        db::query!(tx,r#"UPDATE dispatcher_assignments SET status='cleared',cleared_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          cleared_by={actor},cleared_by_name_snapshot=(SELECT full_name FROM user_rh WHERE id={actor})
          WHERE status='active' AND lower(unit_code)=lower({unit}) AND id IN
          (SELECT assignment_id FROM dispatcher_assignment_members WHERE medic_user_id IN (SELECT value::integer FROM jsonb_array_elements_text({eligible_ids}::jsonb)))"#)
          .statement().await?;
        let (plan,unassigned) = dispatch_plan(eligible);
        let mut counts = [0usize;3];
        for (status,team) in plan {
            let code = assignment_code(tx).await?;
            let note = if status=="respon_lapangan" { format!("Menunggu penempatan lokasi (auto-generate oleh {}).",user.full_name) }
                else { format!("Digenerate otomatis oleh {}.",user.full_name) };
            let row=db::query!(tx,r#"INSERT INTO dispatcher_assignments
              (assignment_code,status_code,unit_code,status,started_at,note,created_by,created_by_name_snapshot)
              SELECT {code},{status},{unit},'active',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',{note},id,full_name
              FROM user_rh WHERE id={actor} RETURNING id"#).select_one().await?.unwrap();
            let assignment:i32=row.try_get("id")?;
            for medic in team {
                let id=medic.id; let name=medic.name; let position=position_label(medic.position.as_deref());
                db::query!(tx,r#"INSERT INTO dispatcher_assignment_members
                  (assignment_id,medic_user_id,medic_name_snapshot,medic_jabatan_snapshot,joined_at)
                  VALUES ({assignment},{id},{name},{position},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
                let message=format!("Status dispatcher Anda diatur otomatis lewat Generate Dispatcher oleh {}.",user.full_name);
                db::query!(tx,"INSERT INTO user_inbox (user_id,title,message,type,is_read) VALUES ({id},'Tugas Dispatcher (Generate)',{message},'dispatcher',0)").statement().await?;
            }
            counts[match status { "standby_resepsionis"=>0, "bantu_igd"=>1, _=>2 }] += 1;
        }
        Ok(Some((counts[0],counts[1],counts[2],unassigned,excluded_pharmacy,excluded_manual,roster_count)))
    }).await?;
    let Some((reception, igd, field, unassigned, excluded_pharmacy, excluded_manual, roster_count)) = result else {
        laravel::abort!(403);
    };
    if roster_count == 0 {
        invalid!(status => "Roster masih kosong. Tambahkan medis ke roster dulu sebelum generate.");
    }
    if reception + igd + field == 0 && unassigned == 0 {
        invalid!(status => "Tidak ada medis di roster yang bisa di-generate (semua sedang jaga farmasi atau berstatus manual).");
    }
    let mut summary = format!(
        "Generate selesai: {} grup dibuat ({reception} Resepsionis, {igd} Bantu IGD, {field} Respon Lapangan)",
        reception + igd + field
    );
    if excluded_pharmacy > 0 {
        summary.push_str(&format!("; {excluded_pharmacy} orang dilewati (sedang jaga farmasi)"));
    }
    if excluded_manual > 0 {
        summary.push_str(&format!(
            "; {excluded_manual} orang dilewati (status manual: istirahat/rapat/kunjungan/lainnya)"
        ));
    }
    if unassigned > 0 {
        summary.push_str(&format!("; {unassigned} orang tetap Tersedia (tidak kebagian slot)"));
    }
    summary.push('.');
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}")).with("status", summary))
}

fn manager_plus(role: &str) -> bool {
    let normalized = role.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    matches!(
        normalized.as_str(),
        "probation manager"
            | "probation_manager"
            | "staff manager"
            | "assistant manager"
            | "assisten manager"
            | "lead manager"
            | "manager"
            | "head manager"
            | "vice director"
            | "director"
    )
}

fn director(role: &str) -> bool {
    matches!(role.trim().to_lowercase().as_str(), "director" | "vice director")
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilter>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    destroy_for(&user, filters, id).await
}

async fn destroy_for(user: &UserRh, filters: UnitFilter, id: i32) -> laravel::Result<Redirect> {
    if !director(&user.role) {
        laravel::abort!(403);
    }
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let deleted = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)")
            .select_one()
            .await?;
        let found = db::query!(
            tx,
            "SELECT id FROM dispatcher_assignments WHERE id={id} AND lower(unit_code)=lower({unit}) FOR UPDATE"
        )
        .select_one()
        .await?;
        if found.is_none() {
            return Ok(false);
        }
        db::query!(tx, "DELETE FROM dispatcher_assignment_members WHERE assignment_id={id}")
            .statement()
            .await?;
        db::query!(tx, "DELETE FROM dispatcher_assignments WHERE id={id}")
            .statement()
            .await?;
        Ok(true)
    })
    .await?;
    if !deleted {
        laravel::abort!(404);
    }
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}"))
        .with("status", "Riwayat dispatcher berhasil dihapus."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyDispatcherAction {
    #[validate(
        required,
        one_of(
            "toggle_supervisor",
            "add_roster_member",
            "remove_roster_member",
            "generate_assignments",
            "create_assignment",
            "clear_assignment",
            "delete_assignment"
        )
    )]
    action: String,
    #[validate(max_length(2000))]
    medic_ids: Option<String>,
    medic_id: Option<i32>,
    assignment_id: Option<i32>,
    #[validate(max_length(50))]
    status_code: Option<String>,
    #[validate(max_length(100))]
    status_label_custom: Option<String>,
    #[validate(max_length(100))]
    coordinate: Option<String>,
    #[validate(max_length(150))]
    location_name: Option<String>,
    #[validate(max_length(2000))]
    koordinasi_note: Option<String>,
    #[validate(max_length(2000))]
    note: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyDispatcherAction>,
) -> laravel::Result<Redirect> {
    let filters = UnitFilter { unit: None };
    match form.action.as_str() {
        "toggle_supervisor" => supervisor_for(&user, filters).await,
        "generate_assignments" => generate_for(&user, filters).await,
        "remove_roster_member" => {
            let Some(medic) = form.medic_id.filter(|id| *id > 0) else {
                invalid!(medic_id => "Data medis tidak valid.");
            };
            roster_for(
                &user,
                filters,
                RosterChange {
                    action: "remove".into(),
                    medic,
                },
            )
            .await
        }
        "clear_assignment" | "delete_assignment" => {
            let Some(id) = form.assignment_id.filter(|id| *id > 0) else {
                invalid!(assignment_id => "Data tugas tidak valid.");
            };
            if form.action == "clear_assignment" {
                clear_for(&user, filters, ClearAssignment { id }).await
            } else {
                destroy_for(&user, filters, id).await
            }
        }
        "add_roster_member" | "create_assignment" => {
            let mut medics = Vec::new();
            for value in form
                .medic_ids
                .as_deref()
                .unwrap_or_default()
                .split(',')
                .filter(|v| !v.trim().is_empty())
            {
                let Ok(id) = value.trim().parse::<i32>() else {
                    invalid!(medic_ids => "Pilihan medis tidak valid.");
                };
                if id <= 0 {
                    invalid!(medic_ids => "Pilihan medis tidak valid.");
                }
                if !medics.contains(&id) {
                    medics.push(id);
                }
            }
            if medics.is_empty() || medics.len() > 100 {
                invalid!(medic_ids => "Pilih minimal satu medis yang valid.");
            }
            if form.action == "add_roster_member" {
                return add_roster_members(&user, &medics).await;
            }
            let status = form.status_code.as_deref().unwrap_or_default();
            if !matches!(
                status,
                "off_duty"
                    | "rapat"
                    | "kunjungan"
                    | "standby_resepsionis"
                    | "bantu_igd"
                    | "respon_lapangan"
                    | "lainnya"
            ) {
                invalid!(status_code => "Status dispatcher tidak valid.");
            }
            assign_for(
                &user,
                filters,
                AssignmentChange {
                    medic: None,
                    medics: Some(medics),
                    status: status.to_owned(),
                    location: form.location_name,
                    coordinate: form.coordinate,
                    custom_label: form.status_label_custom,
                    coordination: form.koordinasi_note,
                    note: form.note,
                },
            )
            .await
        }
        _ => unreachable!(),
    }
}

async fn add_roster_members(user: &UserRh, medics: &[i32]) -> laravel::Result<Redirect> {
    let (unit, _) = selected_unit(user, None).await?;
    let actor = user.id as i32;
    let result = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({unit}), 7821)").select_one().await?;
        if !is_supervisor(tx, &unit, actor).await? { return Ok(false); }
        for medic in medics {
            db::query!(tx, r#"INSERT INTO dispatcher_roster (medic_user_id,unit_code,medic_name_snapshot,added_by,added_by_name_snapshot)
                SELECT u.id,{unit},u.full_name,{actor},a.full_name FROM user_rh u CROSS JOIN user_rh a
                WHERE u.id={medic} AND a.id={actor} AND u.is_active=1
                AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit}) AND lower(u.division)='medis'
                ON CONFLICT (medic_user_id,unit_code) DO NOTHING"#).statement().await?;
        }
        Ok(true)
    }).await?;
    if !result {
        laravel::abort!(403);
    }
    Ok(Redirect::to(&format!("/dashboard/dispatcher?unit={unit}")).with("status", "Roster dispatcher diperbarui."))
}

#[cfg(test)]
mod tests {
    use super::{DispatchMedic, dispatch_plan};

    #[derive(serde::Deserialize)]
    struct GenerateCase {
        positions: Vec<String>,
        groups: Vec<(String, Vec<i32>)>,
        unassigned: usize,
    }

    #[test]
    fn dispatcher_generate_plan_matches_php() {
        let cases: Vec<GenerateCase> =
            serde_json::from_str(include_str!("../../../tests/fixtures/dispatcher-generate-plan.json"))
                .expect("valid PHP reference fixtures");
        for (case_index, case) in cases.into_iter().enumerate() {
            let medics = case
                .positions
                .into_iter()
                .enumerate()
                .map(|(index, position)| DispatchMedic {
                    id: index as i32 + 1,
                    name: format!("QA {}", index + 1),
                    position: Some(position),
                })
                .collect();
            let (groups, unassigned) = dispatch_plan(medics);
            let groups: Vec<_> = groups
                .into_iter()
                .map(|(status, team)| {
                    (
                        status.to_owned(),
                        team.into_iter().map(|medic| medic.id).collect::<Vec<_>>(),
                    )
                })
                .collect();
            assert_eq!(groups, case.groups, "group mismatch in case {case_index}");
            assert_eq!(unassigned, case.unassigned, "unassigned mismatch in case {case_index}");
        }
    }
}
