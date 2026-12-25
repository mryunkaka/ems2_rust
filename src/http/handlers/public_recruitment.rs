use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use laravel::db;
use laravel::http::UploadedFile;
use laravel::http::{Next, Request, Response, middleware};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, OrAbort, Params, Query, Redirect, Session, Valid};
use laravel::rate_limit::{self, Limit};
use laravel::storage;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::recruitment::assessment;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Gate {
    #[serde(default)]
    draft_id: String,
    pub(super) citizen: String,
    pub(super) name: String,
}

fn track_name(track: &str) -> &'static str {
    match track {
        "medical" => "medical_candidate",
        "assistant-manager" => "assistant_manager",
        _ => "",
    }
}

fn gate_key(track: &str) -> String {
    format!("public_recruitment_{track}")
}
fn base(track: &str) -> String {
    format!("/public/recruitment/{track}")
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

async fn open(track: &str) -> laravel::Result<()> {
    if is_closed(track).await? {
        laravel::abort!(403);
    }
    Ok(())
}

async fn is_closed(track: &str) -> laravel::Result<bool> {
    let track = track_name(track);
    if track.is_empty() {
        laravel::abort!(404);
    }
    let row = db::query!("SELECT is_open FROM recruitment_portal_settings WHERE track={track}")
        .select_one()
        .await?;
    Ok(row.map_or(track == "assistant_manager", |r| {
        r.try_get::<i16>("is_open").unwrap_or(0) == 0
    }))
}

fn clear_public_session(session: &Session) {
    for track in ["medical", "assistant-manager"] {
        session.forget(&gate_key(track));
        session.forget(&format!("public_recruitment_started_{track}"));
        crate::http::handlers::recruitment_chat::clear_session(session, track);
    }
}

async fn closed_redirect(session: &Session, track: &str) -> laravel::Result<Option<Redirect>> {
    if is_closed(track).await? {
        clear_public_session(session);
        return Ok(Some(Redirect::to(&base(track))));
    }
    Ok(None)
}

#[middleware]
pub async fn require_open_portal(session: Session, request: Request, next: Next) -> laravel::Result<Response> {
    let path = request.path();
    let track = match path {
        "/public/index.php" | "/public/recruitment_form.php" => "medical",
        "/public/ga_recruitment.php" | "/public/recruitment_form_assistant_manager.php" => "assistant-manager",
        _ => path
            .strip_prefix("/public/recruitment/")
            .and_then(|rest| rest.split('/').next())
            .unwrap_or_default(),
    };
    if let Some(redirect) = closed_redirect(&session, track).await? {
        return Ok(redirect.into_response());
    }
    Ok(next.run(request).await)
}

async fn applicant(gate: &Gate, track: &str) -> laravel::Result<Option<(i32, String)>> {
    let track = track_name(track);
    let row = db::query!(
        r#"SELECT id,status FROM medical_applicants WHERE upper(trim(citizen_id))={gate.citizen}
        AND recruitment_type={track} AND status NOT IN ('accepted','rejected') ORDER BY id DESC LIMIT 1"#
    )
    .select_one()
    .await?;
    row.map(|r| -> laravel::Result<_> { Ok((r.try_get("id")?, r.try_get("status")?)) })
        .transpose()
}

async fn destination(gate: &Gate, track: &str) -> laravel::Result<String> {
    Ok(match applicant(gate, track).await? {
        None => format!("{}/form", base(track)),
        Some((id, status)) if status == "ai_test" => {
            let exists = db::query!("SELECT id FROM ai_test_results WHERE applicant_id={id} LIMIT 1")
                .select_one()
                .await?
                .is_some();
            format!("{}/{}", base(track), if exists { "done" } else { "assessment" })
        }
        Some(_) => format!("{}/done", base(track)),
    })
}

pub(super) async fn current(session: &Session, track: &str) -> laravel::Result<Gate> {
    open(track).await?;
    let Some(gate) = session.get::<Gate>(&gate_key(track)) else {
        laravel::abort!(403);
    };
    Ok(gate)
}

pub async fn index(Params(track): Params<String>, session: Session) -> laravel::Result<Page> {
    let track_db = track_name(&track);
    if track_db.is_empty() {
        laravel::abort!(404);
    }
    let settings = db::query!("SELECT is_open,closed_message FROM recruitment_portal_settings WHERE track={track_db}")
        .select_one()
        .await?;
    let closed = settings.as_ref().map_or(track_db == "assistant_manager", |r| {
        r.try_get::<i16>("is_open").unwrap_or(0) == 0
    });
    let closed_message = settings
        .as_ref()
        .map(|r| r.try_get::<Option<String>>("closed_message"))
        .transpose()?
        .flatten();
    let assistant = track == "assistant-manager";
    if closed {
        clear_public_session(&session);
    }
    let next = if !closed {
        if let Some(gate) = session.get::<Gate>(&gate_key(&track)) {
            Some(destination(&gate, &track).await?)
        } else {
            None
        }
    } else {
        None
    };
    let stage = if closed { "closed" } else { "access" };
    Ok(inertia::render(
        "PublicRecruitment",
        props! { track, assistant, stage, closed_message, next },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct Access {
    #[validate(required, max_length(150))]
    name: String,
    #[validate(required, max_length(50))]
    citizen: String,
}
pub async fn enter(
    Params(track): Params<String>,
    session: Session,
    Valid(f): Valid<Access>,
) -> laravel::Result<Redirect> {
    enter_gate(&track, session, f).await
}

async fn enter_gate(track: &str, session: Session, f: Access) -> laravel::Result<Redirect> {
    open(track).await?;
    if f.name.trim().is_empty() {
        invalid!(name => "Nama IC wajib diisi.");
    }
    let citizen: String = f
        .citizen
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if citizen.is_empty() {
        invalid!(citizen => "Citizen ID wajib diisi.");
    }
    if track == "assistant-manager" && verified_staff(&citizen).await?.is_none() {
        invalid!(citizen => "Citizen ID tidak ditemukan pada akun EMS aktif.");
    }
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| laravel::Error::msg("Sesi pendaftaran tidak dapat dibuat."))?;
    let gate = Gate {
        draft_id: format!("{:032x}", u128::from_le_bytes(nonce)),
        citizen,
        name: f.name.trim().to_owned(),
    };
    let destination = destination(&gate, track).await?;
    let other_track = if track == "medical" {
        "assistant-manager"
    } else {
        "medical"
    };
    session.forget(&gate_key(other_track));
    session.forget(&format!("public_recruitment_started_{other_track}"));
    crate::http::handlers::recruitment_chat::clear_session(&session, other_track);
    crate::http::handlers::recruitment_chat::clear_session(&session, track);
    session.put(&gate_key(track), gate);
    session.forget(&format!("public_recruitment_started_{track}"));
    Ok(Redirect::to(&destination))
}

pub async fn reset(Params(track): Params<String>, session: Session) -> laravel::Result<Redirect> {
    if track_name(&track).is_empty() {
        laravel::abort!(404);
    }
    crate::http::handlers::recruitment_chat::clear_session(&session, &track);
    session.forget(&gate_key(&track));
    session.forget(&format!("public_recruitment_started_{track}"));
    Ok(Redirect::to(&base(&track)))
}

pub async fn form(Params(track): Params<String>, session: Session) -> laravel::Result<Page> {
    let gate = current(&session, &track).await?;
    if applicant(&gate, &track).await?.is_some() {
        laravel::abort!(409);
    }
    let assistant = track == "assistant-manager";
    let identity = if assistant {
        verified_staff(&gate.citizen).await?
    } else {
        None
    };
    if assistant && identity.is_none() {
        laravel::abort!(403);
    }
    Ok(inertia::render(
        "PublicRecruitment",
        props! { track, assistant, stage => "form",
        draft_id => gate.draft_id, name => gate.name, citizen => gate.citizen, identity },
    ))
}

#[derive(Serialize)]
struct Staff {
    id: i32,
    name: String,
    phone: String,
    gender: String,
    division: String,
    joined: String,
    city_duration: String,
    online_schedule: String,
    duty_duration: String,
    batch: Option<i32>,
    document_types: Vec<String>,
    #[serde(skip)]
    documents: BTreeMap<String, String>,
}

async fn verified_staff(citizen: &str) -> laravel::Result<Option<Staff>> {
    let row = db::query!(
        r#"SELECT id,full_name,no_hp_ic,jenis_kelamin,division,tanggal_masuk::text AS joined,batch,
        file_ktp,file_skb,file_sim,file_kta FROM user_rh WHERE upper(trim(citizen_id))={citizen}
        AND is_active=1 AND is_verified=1 ORDER BY id DESC LIMIT 1"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let mut documents = BTreeMap::new();
    for (key, column) in [
        ("ktp_ic", "file_ktp"),
        ("skb", "file_skb"),
        ("sim", "file_sim"),
        ("kta", "file_kta"),
    ] {
        if let Some(path) = row.try_get::<Option<String>>(column)? {
            if !path.trim().is_empty() {
                documents.insert(key.into(), path);
            }
        }
    }
    let id: i32 = row.try_get("id")?;
    let joined: String = row.try_get::<Option<String>>("joined")?.unwrap_or_default();
    let city_duration = join_duration(&joined).await?;
    let (online_schedule, duty_duration) = duty_summary(id).await?;
    Ok(Some(Staff {
        id,
        name: row.try_get("full_name")?,
        phone: row.try_get::<Option<String>>("no_hp_ic")?.unwrap_or_default(),
        gender: row.try_get::<Option<String>>("jenis_kelamin")?.unwrap_or_default(),
        division: row.try_get::<Option<String>>("division")?.unwrap_or_default(),
        joined,
        city_duration,
        online_schedule,
        duty_duration,
        batch: row.try_get("batch")?,
        document_types: documents.keys().cloned().collect(),
        documents,
    }))
}

#[laravel::query]
pub struct StaffSearch {
    q: Option<String>,
}

pub async fn staff_search(
    Query(search): Query<StaffSearch>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let key = format!("recruitment-staff-search:{}", request.ip());
    let limit = Limit::per_minute(15);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;

    let settings = db::query!("SELECT is_open FROM recruitment_portal_settings WHERE track='assistant_manager'")
        .select_one()
        .await?;
    if settings.map_or(true, |r| r.try_get::<i16>("is_open").unwrap_or(0) == 0) {
        return Ok(Json(json!({"items": []})));
    }
    let citizen: String = search
        .q
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if !(6..=20).contains(&citizen.len()) {
        return Ok(Json(json!({"items": []})));
    }
    let Some(staff) = verified_staff(&citizen).await? else {
        return Ok(Json(json!({"items": []})));
    };
    let missing: Vec<&str> = [("ktp_ic", "KTP"), ("skb", "SKB"), ("kta", "KTA"), ("sim", "SIM")]
        .into_iter()
        .filter_map(|(key, label)| (!staff.documents.contains_key(key)).then_some(label))
        .collect();
    Ok(Json(json!({"items": [{
        "id": staff.id, "citizen_id": citizen, "full_name": staff.name,
        "division": "", "role": "", "position": "",
        "batch": staff.batch.map(|b| format!("Batch {b}")).unwrap_or_else(|| "Tanpa Batch".into()),
        "city_duration": staff.city_duration, "online_schedule": staff.online_schedule,
        "duty_duration": staff.duty_duration,
        "documents": {"ktp_ic": staff.documents.contains_key("ktp_ic"), "skb": staff.documents.contains_key("skb"),
            "sim": staff.documents.contains_key("sim"), "kta": staff.documents.contains_key("kta")},
        "missing_documents": missing, "documents_complete": missing.is_empty()
    }]})))
}

async fn join_duration(joined: &str) -> laravel::Result<String> {
    if joined.is_empty() {
        return Ok("-".into());
    }
    let row = db::query!(
        r#"SELECT extract(year FROM age((now() AT TIME ZONE 'Asia/Jakarta')::date,CAST({joined} AS date)))::int AS y,
        extract(month FROM age((now() AT TIME ZONE 'Asia/Jakarta')::date,CAST({joined} AS date)))::int AS m,
        extract(day FROM age((now() AT TIME ZONE 'Asia/Jakarta')::date,CAST({joined} AS date)))::int AS d,
        ((now() AT TIME ZONE 'Asia/Jakarta')::date - CAST({joined} AS date)) AS days"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let y: i32 = row.try_get("y")?;
    let m: i32 = row.try_get("m")?;
    let d: i32 = row.try_get("d")?;
    let days: i32 = row.try_get("days")?;
    if days < 0 {
        return Ok("-".into());
    }
    Ok(if y > 0 {
        format!("{y} tahun{}", if m > 0 { format!(" {m} bulan") } else { String::new() })
    } else if m > 0 {
        format!("{m} bulan{}", if d > 0 { format!(" {d} hari") } else { String::new() })
    } else if days >= 7 {
        format!(
            "{} minggu{}",
            days / 7,
            if days % 7 > 0 {
                format!(" {} hari", days % 7)
            } else {
                String::new()
            }
        )
    } else if days >= 1 {
        format!("{days} hari")
    } else {
        "1 jam".into()
    })
}

async fn duty_summary(id: i32) -> laravel::Result<(String, String)> {
    let rows = db::query!(
        r#"WITH recent AS (
        SELECT session_start, COALESCE(session_end,session_start+duration_seconds*interval '1 second') AS finish
        FROM user_farmasi_sessions WHERE user_id={id} ORDER BY session_start DESC LIMIT 30
      ), days AS (
        SELECT day::date AS day,greatest(session_start,day) AS start_at,least(finish,day+interval '1 day') AS end_at
        FROM recent CROSS JOIN LATERAL generate_series(date_trunc('day',session_start),
          date_trunc('day',least(finish,session_start+interval '31 days')),interval '1 day') day
        WHERE finish>session_start AND day<finish
      ), totals AS (
        SELECT day,sum(extract(epoch FROM end_at-start_at)) AS seconds FROM days GROUP BY day
      ), buckets AS (
        SELECT * FROM (VALUES (0,660,900),(1,900,1080),(2,1080,1440),(3,0,300),(4,300,660)) b(idx,lo,hi)
      ), ranges AS (
        SELECT idx,day, min(greatest(start_at,day+lo*interval '1 minute')) AS lo_at,
          max(least(end_at,day+hi*interval '1 minute')) AS hi_at
        FROM days CROSS JOIN buckets WHERE end_at>day+lo*interval '1 minute' AND start_at<day+hi*interval '1 minute'
        GROUP BY idx,day
      ), averages AS (
        SELECT idx,round(avg(extract(epoch FROM lo_at::time)/60))::int AS lo,
          round(avg(CASE WHEN hi_at::date>day THEN 0 ELSE extract(epoch FROM hi_at::time)/60 END))::int AS hi
        FROM ranges GROUP BY idx
      )
      SELECT b.idx,a.lo,a.hi,(SELECT round(avg(seconds))::bigint FROM totals) AS seconds
      FROM buckets b LEFT JOIN averages a ON a.idx=b.idx ORDER BY b.idx"#
    )
    .select()
    .await?;
    let seconds = rows
        .first()
        .map(|r| r.try_get::<Option<i64>>("seconds"))
        .transpose()?
        .flatten()
        .unwrap_or(0);
    if seconds <= 0 {
        return Ok(("-".into(), "-".into()));
    }
    let labels = ["Siang", "Sore", "Malam", "Subuh", "Pagi"];
    let mut lines = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let lo = row.try_get::<Option<i32>>("lo")?.unwrap_or(0);
        let hi = row.try_get::<Option<i32>>("hi")?.unwrap_or(0);
        let clock = |m: i32| format!("{:02}:{:02}", (m % 1440) / 60, m % 60);
        lines.push(if hi > lo {
            format!("{} jam {}-{}", labels[i], clock(lo), clock(hi))
        } else {
            format!("{} jam -", labels[i])
        });
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let duration = if hours > 0 {
        format!(
            "Rata-rata {hours} jam{} per hari",
            if minutes > 0 {
                format!(" {minutes} menit")
            } else {
                String::new()
            }
        )
    } else {
        format!("Rata-rata {} menit per hari", minutes.max(1))
    };
    Ok((lines.join("\n"), duration))
}

async fn existing_photo(citizen: &str, phone: &str, kind: &str, candidate: &str) -> laravel::Result<Option<Vec<u8>>> {
    if candidate.is_empty() || phone.is_empty() {
        return Ok(None);
    }
    let rows = db::query!(
        r#"SELECT CASE {kind}::text WHEN 'ktp_ic' THEN file_ktp WHEN 'skb' THEN file_skb WHEN 'sim' THEN file_sim END AS path
           FROM user_rh WHERE upper(trim(citizen_id))={citizen} AND trim(no_hp_ic)={phone} LIMIT 2"#
    ).select().await?;
    let [row] = rows.as_slice() else { return Ok(None) };
    let Some(path) = row.try_get::<Option<String>>("path")? else {
        return Ok(None);
    };
    let path = path.trim();
    if path != candidate || !(path.starts_with("storage/user_docs/") || path.starts_with("user-documents/")) {
        return Ok(None);
    }
    let root = std::path::Path::new("storage/app/private");
    if path.split('/').any(|part| matches!(part, "." | ".." | "")) || path.contains('\\') {
        return Ok(None);
    }
    let Ok(file) = tokio::fs::canonicalize(root.join(path)).await else {
        return Ok(None);
    };
    let base = if path.starts_with("storage/") {
        "storage/user_docs"
    } else {
        "user-documents"
    };
    if !file.starts_with(tokio::fs::canonicalize(root.join(base)).await?)
        || !file.metadata().is_ok_and(|m| m.is_file() && m.len() <= 8 * 1024 * 1024)
    {
        return Ok(None);
    }
    Ok(tokio::fs::read(file).await.ok())
}

fn prepare_applicant_photo(raw: &[u8]) -> Option<Vec<u8>> {
    use image::{ImageReader, Limits, RgbImage, codecs::jpeg::JpegEncoder, imageops::FilterType};
    let mut reader = ImageReader::new(std::io::Cursor::new(raw)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut photo = reader.decode().ok()?;
    if photo.width().max(photo.height()) > 2400 {
        photo = photo.resize(2400, 2400, FilterType::Triangle);
    }
    let pixels = photo.into_rgba8();
    let rgb = RgbImage::from_fn(pixels.width(), pixels.height(), |x, y| {
        let [r, g, b, a] = pixels.get_pixel(x, y).0;
        image::Rgb([r, g, b].map(|c| 255 - ((255 - u16::from(c)) * u16::from(a) / 255) as u8))
    });
    let mut output = Vec::new();
    for quality in [90, 86, 82, 78, 74, 70, 66] {
        output.clear();
        JpegEncoder::new_with_quality(&mut output, quality)
            .encode_image(&rgb)
            .ok()?;
        if output.len() <= 500 * 1024 {
            break;
        }
    }
    Some(output)
}

#[laravel::input]
#[validate(anyone)]
pub struct ApplicationInput {
    verified_user_id: Option<i32>,
    batch_display: Option<String>,
    #[validate(required, min_value(1), max_value(120))]
    age: i32,
    #[validate(max_length(150))]
    name: String,
    #[validate(one_of("Laki-laki", "Perempuan"))]
    gender: String,
    #[validate(max_length(30))]
    phone: String,
    #[validate(required, max_length(10000))]
    experience: String,
    #[validate(max_length(100))]
    city_duration: String,
    #[validate(max_length(150))]
    online_schedule: String,
    #[validate(required, max_length(10000))]
    other_responsibility: String,
    #[validate(required, max_length(10000))]
    motivation: String,
    #[validate(required, max_length(10000))]
    work_principle: String,
    #[validate(required, one_of("ya", "tidak"))]
    academy_ready: String,
    #[validate(required, one_of("ya", "tidak"))]
    rule_commitment: String,
    #[validate(max_length(150))]
    duty_duration: String,
    #[validate(max_length(512))]
    existing_doc_ktp_ic: Option<String>,
    #[validate(max_length(512))]
    existing_doc_skb: Option<String>,
    #[validate(max_length(512))]
    existing_doc_sim: Option<String>,
    #[validate(image, max_kilobytes(1024))]
    ktp_ic: Option<UploadedFile>,
    #[validate(image, max_kilobytes(1024))]
    skb: Option<UploadedFile>,
    #[validate(image, max_kilobytes(1024))]
    sim: Option<UploadedFile>,
}

pub async fn store(
    Params(track): Params<String>,
    session: Session,
    Valid(f): Valid<ApplicationInput>,
) -> laravel::Result<Redirect> {
    store_application(track, session, f).await
}

#[laravel::input]
#[validate(anyone)]
pub struct LegacyApplicationInput {
    verified_user_id: Option<i32>,
    batch_display: Option<String>,
    #[validate(required, one_of("medical_candidate", "assistant_manager"))]
    recruitment_type: String,
    #[validate(required, max_length(50))]
    citizen_id: String,
    #[validate(required, min_value(1), max_value(120))]
    ooc_age: i32,
    #[validate(max_length(150))]
    ic_name: Option<String>,
    #[validate(one_of("Laki-laki", "Perempuan"))]
    jenis_kelamin: Option<String>,
    #[validate(max_length(30))]
    ic_phone: Option<String>,
    #[validate(required, max_length(10000))]
    medical_experience: String,
    #[validate(max_length(100))]
    city_duration: Option<String>,
    #[validate(max_length(150))]
    online_schedule: Option<String>,
    #[validate(required, max_length(10000))]
    other_city_responsibility: String,
    #[validate(required, max_length(10000))]
    motivation: String,
    #[validate(required, max_length(10000))]
    work_principle: String,
    #[validate(required, one_of("ya", "tidak"))]
    academy_ready: String,
    #[validate(required, one_of("ya", "tidak"))]
    rule_commitment: String,
    #[validate(max_length(150))]
    duty_duration: Option<String>,
    #[validate(max_length(512))]
    existing_doc_ktp_ic: Option<String>,
    #[validate(max_length(512))]
    existing_doc_skb: Option<String>,
    #[validate(max_length(512))]
    existing_doc_sim: Option<String>,
    #[validate(image, max_kilobytes(1024))]
    ktp_ic: Option<UploadedFile>,
    #[validate(image, max_kilobytes(1024))]
    skb: Option<UploadedFile>,
    #[validate(image, max_kilobytes(1024))]
    sim: Option<UploadedFile>,
}

pub async fn legacy_store(session: Session, Valid(f): Valid<LegacyApplicationInput>) -> laravel::Result<Redirect> {
    let track = match f.recruitment_type.as_str() {
        "medical_candidate" => "medical",
        "assistant_manager" => "assistant-manager",
        _ => laravel::abort!(422),
    };
    if let Some(redirect) = closed_redirect(&session, track).await? {
        return Ok(redirect);
    }
    let gate = current(&session, track).await?;
    let citizen: String = f
        .citizen_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if citizen != gate.citizen {
        laravel::abort!(403);
    }
    let input = ApplicationInput {
        verified_user_id: f.verified_user_id,
        batch_display: f.batch_display,
        age: f.ooc_age,
        name: f.ic_name.unwrap_or_default(),
        gender: f.jenis_kelamin.unwrap_or_default(),
        phone: f.ic_phone.unwrap_or_default(),
        experience: f.medical_experience,
        city_duration: f.city_duration.unwrap_or_default(),
        online_schedule: f.online_schedule.unwrap_or_default(),
        other_responsibility: f.other_city_responsibility,
        motivation: f.motivation,
        work_principle: f.work_principle,
        academy_ready: f.academy_ready,
        rule_commitment: f.rule_commitment,
        duty_duration: f.duty_duration.unwrap_or_default(),
        existing_doc_ktp_ic: f.existing_doc_ktp_ic,
        existing_doc_skb: f.existing_doc_skb,
        existing_doc_sim: f.existing_doc_sim,
        ktp_ic: f.ktp_ic,
        skb: f.skb,
        sim: f.sim,
    };
    store_application(track.to_owned(), session, input).await
}

async fn store_application(track: String, session: Session, f: ApplicationInput) -> laravel::Result<Redirect> {
    let gate = current(&session, &track).await?;
    let assistant = track == "assistant-manager";
    let track_db = track_name(&track);
    let staff = if assistant {
        verified_staff(&gate.citizen).await?
    } else {
        None
    };
    if let Some(staff) = &staff {
        if f.verified_user_id != Some(staff.id) {
            invalid!(verified_user_id => "Pilih ulang akun EMS yang sesuai dengan Citizen ID.");
        }
        if let Some(batch) = f.batch_display.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if batch.parse::<i32>().ok().is_none_or(|n| Some(n) != staff.batch) {
                invalid!(batch_display => "Batch akun EMS berubah. Muat ulang formulir.");
            }
        }
    }
    if assistant
        && staff
            .as_ref()
            .is_none_or(|s| s.name.is_empty() || s.phone.is_empty() || s.gender.is_empty() || s.documents.len() != 4)
    {
        invalid!(name => "Identitas dan empat dokumen akun EMS harus lengkap.");
    }
    if !assistant
        && (f.name.trim().is_empty()
            || f.phone.trim().is_empty()
            || f.gender.is_empty()
            || f.city_duration.trim().is_empty()
            || f.online_schedule.trim().is_empty()
            || f.duty_duration.trim().is_empty()
            || (f.ktp_ic.is_none() && f.existing_doc_ktp_ic.is_none())
            || (f.skb.is_none() && f.existing_doc_skb.is_none())
            || (f.sim.is_none() && f.existing_doc_sim.is_none()))
    {
        invalid!(name => "Identitas, pengalaman duty, dan tiga dokumen wajib diisi.");
    }
    if assistant
        && [
            (f.experience.as_str(), 80),
            (f.other_responsibility.as_str(), 30),
            (f.motivation.as_str(), 120),
            (f.work_principle.as_str(), 120),
        ]
        .iter()
        .any(|(s, n)| s.trim().chars().count() < *n)
    {
        invalid!(experience => "Panjang jawaban belum memenuhi ketentuan jalur asisten manager.");
    }
    let mut documents: Vec<(String, String)> = Vec::new();
    let disk = storage::disk("local")?;
    if let Some(staff) = &staff {
        let mut contents = Vec::new();
        for (kind, original) in &staff.documents {
            let safe = |path: &str| {
                (path.starts_with("user-documents/") || path.starts_with("storage/user_docs/"))
                    && !path.contains('\\')
                    && !path.split('/').any(|s| s.is_empty() || s == "." || s == "..")
            };
            let root = std::path::Path::new("storage/app/private");
            let path = if safe(original) && root.join(original).is_file() {
                original.clone()
            } else {
                let hash: String = Sha256::digest(original.as_bytes())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let recovered = db::query!(
                    "SELECT file_path FROM user_document_recoveries WHERE user_id={staff.id} AND reference_hash={hash}"
                )
                .select_one()
                .await?
                .and_then(|r| r.try_get::<String>("file_path").ok());
                let Some(path) = recovered.filter(|p| safe(p) && p.starts_with("user-documents/recovered/")) else {
                    invalid!(name => "Dokumen akun EMS perlu dipulihkan terlebih dahulu.");
                };
                path
            };
            let bytes = tokio::fs::read(root.join(&path))
                .await
                .map_err(|_| laravel::Error::msg("Dokumen akun EMS tidak tersedia."))?;
            contents.push((kind.clone(), path, bytes));
        }
        for (kind, path, bytes) in contents {
            let token = db::query!("SELECT replace(gen_random_uuid()::text,'-','') AS token")
                .select_one()
                .await?
                .or_abort(500)?
                .try_get::<String>("token")?;
            let ext = path.rsplit('.').next().unwrap_or("jpg");
            let dest = format!("applicant-documents/{token}.{ext}");
            if let Err(e) = disk.put(&dest, bytes.as_slice()).await {
                for (_, p) in &documents {
                    let _ = disk.delete(p).await;
                }
                return Err(e);
            }
            documents.push((kind, dest));
        }
    } else {
        let mut photos = Vec::new();
        for (kind, file, existing) in [
            ("ktp_ic", f.ktp_ic.as_ref(), f.existing_doc_ktp_ic.as_deref()),
            ("skb", f.skb.as_ref(), f.existing_doc_skb.as_deref()),
            ("sim", f.sim.as_ref(), f.existing_doc_sim.as_deref()),
        ] {
            let raw = if let Some(file) = file {
                file.bytes().await?.to_vec()
            } else {
                let candidate = existing.unwrap_or_default().trim();
                let Some(bytes) = existing_photo(&gate.citizen, f.phone.trim(), kind, candidate).await? else {
                    invalid!(documents => "Dokumen lama tidak dapat diverifikasi. Unggah ulang KTP, SKB, atau SIM.");
                };
                bytes
            };
            let Some(photo) = tokio::task::spawn_blocking(move || prepare_applicant_photo(&raw))
                .await
                .map_err(|_| laravel::Error::msg("Pemrosesan foto terhenti."))?
            else {
                invalid!(documents => "Foto KTP, SKB, atau SIM tidak dapat dibaca. Gunakan JPG atau PNG yang valid.");
            };
            photos.push((kind, photo));
        }
        let token = db::query!("SELECT replace(gen_random_uuid()::text,'-','') AS token")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get::<String>("token")?;
        for (kind, photo) in photos {
            let path = format!("applicant-documents/{token}-{kind}.jpg");
            if let Err(e) = disk.put(&path, photo.as_slice()).await {
                for (_, p) in &documents {
                    let _ = disk.delete(p).await;
                }
                return Err(e);
            }
            documents.push((kind.into(), path));
        }
    }
    let result = db::transaction(async |tx| {
        let lock = format!("public-recruitment:{track_db}:{}", gate.citizen);
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))")
            .statement()
            .await?;
        let settings = db::query!(
            tx,
            "SELECT is_open,current_batch FROM recruitment_portal_settings WHERE track={track_db} FOR SHARE"
        )
        .select_one()
        .await?;
        if settings.as_ref().map_or(track_db == "assistant_manager", |r| {
            r.try_get::<i16>("is_open").unwrap_or(0) == 0
        }) {
            invalid!(name => "Portal rekrutmen ditutup.");
        }
        if db::query!(
            tx,
            r#"SELECT id FROM medical_applicants WHERE upper(trim(citizen_id))={gate.citizen}
            AND recruitment_type={track_db} AND status NOT IN ('accepted','rejected') LIMIT 1"#
        )
        .select_one()
        .await?
        .is_some()
        {
            invalid!(name => "Pendaftaran aktif sudah tersedia.");
        }
        let (city_duration, online_schedule, duty_duration) = if let Some(s) = &staff {
            (
                s.city_duration.as_str(),
                s.online_schedule.as_str(),
                s.duty_duration.as_str(),
            )
        } else {
            (
                f.city_duration.as_str(),
                f.online_schedule.as_str(),
                f.duty_duration.as_str(),
            )
        };
        let (name, phone, gender, division) = if let Some(s) = &staff {
            (
                s.name.as_str(),
                s.phone.as_str(),
                s.gender.as_str(),
                Some(s.division.as_str()),
            )
        } else {
            (f.name.as_str(), f.phone.as_str(), f.gender.as_str(), None)
        };
        let batch = if assistant {
            Some(
                settings
                    .as_ref()
                    .map(|r| r.try_get::<i32>("current_batch"))
                    .transpose()?
                    .unwrap_or(1),
            )
        } else {
            None
        };
        let role = if assistant { Some("Probation Manager") } else { None };
        let id = db::query!(
            tx,
            r#"INSERT INTO medical_applicants
            (ic_name,citizen_id,jenis_kelamin,ooc_age,ic_phone,medical_experience,city_duration,online_schedule,
             other_city_responsibility,motivation,work_principle,academy_ready,rule_commitment,duty_duration,
             recruitment_type,target_role,target_division,ga_batch,status)
            VALUES ({name},{gate.citizen},{gender},{f.age},{phone},{f.experience},{city_duration},{online_schedule},
            {f.other_responsibility},{f.motivation},{f.work_principle},{f.academy_ready},{f.rule_commitment},
            {duty_duration},{track_db},{role},{division},{batch},'ai_test') RETURNING id"#
        )
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
        for (kind, path) in &documents {
            db::query!(
                tx,
                "INSERT INTO applicant_documents (applicant_id,document_type,file_path) VALUES ({id},{kind},{path})"
            )
            .statement()
            .await?;
        }
        Ok(id)
    })
    .await;
    if let Err(e) = result {
        for (_, p) in &documents {
            let _ = disk.delete(p).await;
        }
        return Err(e);
    }
    session.forget(&format!("public_recruitment_started_{track}"));
    Ok(Redirect::to(&format!("{}/assessment", base(&track))))
}

pub async fn test(Params(track): Params<String>, session: Session) -> laravel::Result<Page> {
    let gate = current(&session, &track).await?;
    let Some((id, status)) = applicant(&gate, &track).await? else {
        laravel::abort!(403);
    };
    if status != "ai_test"
        || db::query!("SELECT id FROM ai_test_results WHERE applicant_id={id} LIMIT 1")
            .select_one()
            .await?
            .is_some()
    {
        laravel::abort!(409);
    }
    let started = session
        .get::<i64>(&format!("public_recruitment_started_{track}"))
        .is_some();
    let assistant = track == "assistant-manager";
    let questions = assessment::questions(assistant, id);
    Ok(inertia::render(
        "PublicRecruitment",
        props! { track, assistant, applicant_id => id, stage => if started { "assessment" } else { "instructions" }, questions => if started { questions } else { Vec::new() } },
    ))
}

pub async fn start_test(Params(track): Params<String>, session: Session) -> laravel::Result<Redirect> {
    let gate = current(&session, &track).await?;
    let Some((id, status)) = applicant(&gate, &track).await? else {
        laravel::abort!(403);
    };
    if status != "ai_test"
        || db::query!("SELECT id FROM ai_test_results WHERE applicant_id={id} LIMIT 1")
            .select_one()
            .await?
            .is_some()
    {
        laravel::abort!(409);
    }
    let key = format!("public_recruitment_started_{track}");
    if session.get::<i64>(&key).is_none() {
        session.put(&key, now());
    }
    Ok(Redirect::to(&format!("{}/assessment", base(&track))))
}

#[laravel::input]
#[validate(anyone)]
pub struct Answers {
    answers: BTreeMap<u32, String>,
}
pub async fn submit_test(
    Params(track): Params<String>,
    session: Session,
    Valid(f): Valid<Answers>,
) -> laravel::Result<Redirect> {
    submit_assessment(track, session, f).await
}

#[laravel::input]
#[validate(anyone)]
pub struct LegacyAssessmentInput {
    #[validate(required, min_value(1))]
    applicant_id: i32,
    #[validate(required, one_of("medical_candidate", "assistant_manager"))]
    recruitment_type: String,
}

pub async fn legacy_submit_test(session: Session, mut request: Request) -> laravel::Result<Redirect> {
    request.load_input().await?;
    let input: LegacyAssessmentInput = request.validate().await?;
    let track = match input.recruitment_type.as_str() {
        "medical_candidate" => "medical",
        "assistant_manager" => "assistant-manager",
        _ => laravel::abort!(422),
    };
    if let Some(redirect) = closed_redirect(&session, track).await? {
        return Ok(redirect);
    }
    let gate = current(&session, track).await?;
    if applicant(&gate, track)
        .await?
        .is_none_or(|(id, _)| id != input.applicant_id)
    {
        laravel::abort!(403);
    }
    request.transform_input(|fields| {
        let answers = fields
            .iter()
            .filter_map(|(key, value)| {
                let id = key.strip_prefix('q')?;
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                Some((id.to_owned(), value.clone()))
            })
            .collect();
        fields.insert("answers".to_owned(), serde_json::Value::Object(answers));
    });
    let answers: Answers = request.validate().await?;
    submit_assessment(track.to_owned(), session, answers).await
}

async fn submit_assessment(track: String, session: Session, f: Answers) -> laravel::Result<Redirect> {
    let gate = current(&session, &track).await?;
    let Some((id, _)) = applicant(&gate, &track).await? else {
        laravel::abort!(403);
    };
    let assistant = track == "assistant-manager";
    let Some(start) = session.get::<i64>(&format!("public_recruitment_started_{track}")) else {
        laravel::abort!(403);
    };
    if !assessment::valid_answers(assistant, id, &f.answers) {
        invalid!(answers => "Jawab seluruh pertanyaan dengan Ya atau Tidak.");
    }
    let duration = (now() - start).clamp(0, i32::MAX as i64) as i32;
    db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT status,rule_commitment,other_city_responsibility,motivation FROM medical_applicants WHERE id={id} FOR UPDATE")
            .select_one().await?.or_abort(404)?;
        if row.try_get::<String>("status")? != "ai_test" ||
            db::query!(tx,"SELECT id FROM ai_test_results WHERE applicant_id={id} LIMIT 1").select_one().await?.is_some() {
            invalid!(answers => "Assessment sudah dikirim.");
        }
        let result = assessment::evaluate(assistant,&f.answers,duration,
            &row.try_get::<Option<String>>("rule_commitment")?.unwrap_or_default(),
            &row.try_get::<Option<String>>("other_city_responsibility")?.unwrap_or_default(),
            &row.try_get::<Option<String>>("motivation")?.unwrap_or_default());
        let score = |key: &str| result.scores.get(key).copied().unwrap_or(50.0) as i32;
        let total = result.total;
        let answers = serde_json::to_string(&f.answers).unwrap_or_default();
        let flags = json!({"bias":result.bias,"cross":result.cross}).to_string();
        let focus=score("focus"); let consistency=score("consistency"); let social=score("social");
        let attitude=score("emotional_stability"); let loyalty=score("obedience"); let honesty=score("honesty_humility");
        db::query!(tx,r#"INSERT INTO ai_test_results (applicant_id,answers_json,duration_seconds,score_total,focus_score,
            consistency_score,social_score,attitude_score,loyalty_score,honesty_score,risk_flags,personality_summary,decision)
            VALUES ({id},{answers},{duration},CAST({total} AS numeric),{focus},{consistency},{social},{attitude},{loyalty},{honesty},
            {flags},{result.narrative},{result.decision})"#).statement().await?;
        db::query!(tx,"UPDATE medical_applicants SET status='ai_completed' WHERE id={id}").statement().await?;
        Ok(())
    }).await?;
    session.forget(&format!("public_recruitment_started_{track}"));
    Ok(Redirect::to(&format!("{}/done", base(&track))))
}

pub async fn done(Params(track): Params<String>, session: Session) -> laravel::Result<Page> {
    let gate = current(&session, &track).await?;
    if destination(&gate, &track).await? != format!("{}/done", base(&track)) {
        laravel::abort!(403);
    }
    let assistant = track == "assistant-manager";
    Ok(inertia::render(
        "PublicRecruitment",
        props! { track, assistant, stage => "done" },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct LegacyAccess {
    #[validate(required, max_length(150))]
    ic_name: String,
    #[validate(required, max_length(50))]
    citizen_id: String,
}

pub async fn legacy_medical_enter(session: Session, Valid(f): Valid<LegacyAccess>) -> laravel::Result<Redirect> {
    enter_gate(
        "medical",
        session,
        Access {
            name: f.ic_name,
            citizen: f.citizen_id,
        },
    )
    .await
}

pub async fn legacy_assistant_enter(session: Session, Valid(f): Valid<LegacyAccess>) -> laravel::Result<Redirect> {
    enter_gate(
        "assistant-manager",
        session,
        Access {
            name: f.ic_name,
            citizen: f.citizen_id,
        },
    )
    .await
}

#[laravel::query]
pub struct LegacyGateQuery {
    reset: Option<String>,
}

fn legacy_gate(track: &str, session: Session, query: LegacyGateQuery) -> Redirect {
    if query.reset.as_deref() == Some("1") {
        crate::http::handlers::recruitment_chat::clear_session(&session, track);
        session.forget(&gate_key(track));
        session.forget(&format!("public_recruitment_started_{track}"));
    }
    Redirect::to(&base(track))
}

pub async fn legacy_medical(session: Session, Query(query): Query<LegacyGateQuery>) -> Redirect {
    legacy_gate("medical", session, query)
}
pub async fn legacy_assistant(session: Session, Query(query): Query<LegacyGateQuery>) -> Redirect {
    legacy_gate("assistant-manager", session, query)
}

#[laravel::query]
pub struct LegacyClosedQuery {
    track: Option<String>,
}

pub async fn legacy_closed(Query(query): Query<LegacyClosedQuery>) -> Redirect {
    let raw = query.track.as_deref().unwrap_or_default().trim().to_lowercase();
    let track = match raw.as_str() {
        "assistant_manager" | "assistant-manager" | "assistant manager" | "assisten_manager" | "assisten manager" => {
            "assistant-manager"
        }
        _ => "medical",
    };
    Redirect::to(&base(track))
}
pub async fn legacy_medical_form(session: Session) -> laravel::Result<Redirect> {
    legacy_form_destination(&session, "medical").await
}
pub async fn legacy_assistant_form(session: Session) -> laravel::Result<Redirect> {
    legacy_form_destination(&session, "assistant-manager").await
}

async fn legacy_form_destination(session: &Session, track: &str) -> laravel::Result<Redirect> {
    if let Some(redirect) = closed_redirect(session, track).await? {
        return Ok(redirect);
    }
    let Some(gate) = session.get::<Gate>(&gate_key(track)) else {
        return Ok(Redirect::to(&base(track)));
    };
    Ok(Redirect::to(&destination(&gate, track).await?))
}

pub async fn legacy_assessment(session: Session) -> laravel::Result<Redirect> {
    legacy_destination(&session).await
}

pub async fn legacy_done(session: Session) -> laravel::Result<Redirect> {
    legacy_destination(&session).await
}

async fn legacy_destination(session: &Session) -> laravel::Result<Redirect> {
    for track in ["medical", "assistant-manager"] {
        if let Some(gate) = session.get::<Gate>(&gate_key(track)) {
            if let Some(redirect) = closed_redirect(session, track).await? {
                return Ok(redirect);
            }
            if applicant(&gate, track).await?.is_some() {
                let target = destination(&gate, track).await?;
                return Ok(Redirect::to(&target));
            }
            return Ok(Redirect::to(&format!("{}/form", base(track))));
        }
    }
    Ok(Redirect::to("/public/recruitment/medical"))
}

// The router strips trailing slashes when registering routes.
pub async fn directory_or_not_found(request: Request) -> laravel::Result<Redirect> {
    if request.path() == "/public/" && matches!(request.method().as_str(), "GET" | "HEAD") {
        let reset = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .any(|(key, value)| key == "reset" && value == "1");
        return Ok(Redirect::to(if reset {
            "/public/index.php?reset=1"
        } else {
            "/public/index.php"
        }));
    }
    laravel::abort!(404);
}
