use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, Query, Response, StatusCode};
use serde_json::{Value, json};

use crate::models::UserRh;

#[laravel::query]
pub struct JobQuery {
    job_id: Option<i64>,
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"ok":false,"error":message}))).into_response()
}

async fn job_status(id: i64, user: u64) -> laravel::Result<Option<Value>> {
    let row = db::query!("SELECT id,status,feature_label,result_json,error_message,queued_at::text AS queued_at,started_at::text AS started_at,extract(epoch FROM (CURRENT_TIMESTAMP::timestamp-queued_at))::bigint AS waited,extract(epoch FROM (CURRENT_TIMESTAMP::timestamp-started_at))::bigint AS running,CASE WHEN status='queued' THEN (SELECT count(*) FROM system_ai_request_queue q WHERE q.status='queued' AND (q.queued_at,q.id)<=(system_ai_request_queue.queued_at,system_ai_request_queue.id)) END AS position FROM system_ai_request_queue WHERE id={id} AND requester_id={user}")
        .select_one().await?;
    let Some(row) = row else { return Ok(None) };
    let status: String = row.try_get("status")?;
    let queued: String = row.try_get("queued_at")?;
    let started: Option<String> = row.try_get("started_at")?;
    let ahead_rows = db::query!("SELECT q.feature_label,coalesce(nullif(u.full_name,''),'Pengguna') AS requester,extract(epoch FROM (CURRENT_TIMESTAMP::timestamp-q.queued_at))::bigint AS seconds,q.queued_at::text AS queued_at FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id=q.requester_id WHERE {status}='queued' AND q.status='queued' AND (q.queued_at,q.id)<({queued}::timestamp,{id}) ORDER BY q.queued_at,q.id")
        .select().await?;
    let mut ahead = Vec::new();
    for r in ahead_rows {
        ahead.push(json!({"feature_label":r.try_get::<String>("feature_label")?,"requester_name":r.try_get::<String>("requester")?,"queued_at":r.try_get::<String>("queued_at")?,"waited_seconds":r.try_get::<i64>("seconds")?.max(0)}));
    }
    let rows = db::query!("SELECT q.feature_label,coalesce(nullif(u.full_name,''),'Pengguna') AS requester,extract(epoch FROM (CURRENT_TIMESTAMP::timestamp-q.started_at))::bigint AS seconds FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id=q.requester_id WHERE q.status='running' ORDER BY q.started_at,q.id")
        .select().await?;
    let mut active = Vec::new();
    for r in rows {
        active.push(json!({"feature_label":r.try_get::<String>("feature_label")?,"requester_name":r.try_get::<String>("requester")?,"running_seconds":r.try_get::<Option<i64>>("seconds")?.unwrap_or_default().max(0)}));
    }
    let avg: i64 = db::query!("SELECT coalesce(round(avg(seconds)),60)::bigint AS seconds FROM (SELECT extract(epoch FROM (completed_at-started_at)) AS seconds FROM system_ai_request_queue WHERE status='completed' AND completed_at>started_at ORDER BY completed_at DESC LIMIT 20) recent")
        .select_one().await?.unwrap().try_get("seconds")?;
    let concurrency: i16 = db::query!("SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1")
        .select_one()
        .await?
        .map(|r| r.try_get::<i16>("ai_max_concurrent_requests"))
        .transpose()?
        .unwrap_or(1)
        .max(1);
    let waited = if status == "queued" {
        row.try_get::<i64>("waited")?.max(0)
    } else {
        0
    };
    let running = if status == "running" && started.is_some() {
        row.try_get::<Option<i64>>("running")?.unwrap_or_default().max(0)
    } else {
        0
    };
    let estimated = if status == "queued" {
        ((ahead.len() + active.len()) as i64 + i64::from(concurrency) - 1) / i64::from(concurrency) * avg.clamp(15, 600)
    } else {
        0
    };
    let mut body = json!({"ok":true,"job_id":id,"status":status,"feature_label":row.try_get::<String>("feature_label")?,
        "position":row.try_get::<Option<i64>>("position")?,"waited_seconds":waited,"estimated_wait_seconds":estimated,
        "job_running_seconds":running,"worker_delayed":status=="queued" && waited>=75 && active.is_empty(),
        "queue_ahead":ahead,"active":active});
    if status == "completed" {
        let result: Option<String> = row.try_get("result_json")?;
        body["result"] = result
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
    }
    if status == "failed" {
        body["error"] = json!(
            row.try_get::<Option<String>>("error_message")?
                .unwrap_or_else(|| "Pekerjaan AI gagal.".into())
        );
    }
    Ok(Some(body))
}

pub async fn status(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<JobQuery>,
) -> laravel::Result<Response> {
    let id = query.job_id.unwrap_or_default();
    if id <= 0 {
        return Ok(error(StatusCode::BAD_REQUEST, "ID pekerjaan tidak valid."));
    }
    let Some(body) = job_status(id, user.id).await? else {
        return Ok(error(StatusCode::NOT_FOUND, "Pekerjaan tidak ditemukan."));
    };
    Ok(Json(body).with_header("cache-control", "no-store"))
}

pub async fn wait(Authenticated(user): Authenticated<UserRh>, Query(query): Query<JobQuery>) -> laravel::Result<Page> {
    let id = query.job_id.unwrap_or_default();
    let Some(body) = job_status(id, user.id).await? else {
        laravel::abort!(404);
    };
    let row = db::query!(
        "SELECT job_type,references_json FROM system_ai_request_queue WHERE id={id} AND requester_id={user.id}::bigint"
    )
    .select_one()
    .await?
    .unwrap();
    let kind: String = row.try_get("job_type")?;
    let refs: String = row.try_get("references_json")?;
    let refs: Value = serde_json::from_str(&refs).unwrap_or_default();
    let next = safe_return(refs["return_to"].as_str()).or_else(|| match kind.as_str() {
        "candidate_interview_prepare" => refs["applicant_id"]
            .as_i64()
            .filter(|id| *id > 0)
            .map(|id| format!("/dashboard/candidate-interviews/{id}")),
        "medical_record_validation" => refs["record_id"]
            .as_i64()
            .filter(|id| *id > 0)
            .map(|id| format!("/dashboard/medical-records/{id}")),
        "roxy_chat" => Some("/dashboard/roxy-chat".into()),
        "training_group_generate" => refs["batch"].as_i64().filter(|n| (1..=26).contains(n)).map(|batch| {
            format!(
                "/dashboard/training-groups?batch={batch}&unit={}",
                refs["unit"]
                    .as_str()
                    .filter(|u| matches!(*u, "roxwood" | "alta"))
                    .unwrap_or("roxwood")
            )
        }),
        _ => None,
    });
    Ok(inertia::render(
        "AiQueue",
        props! {job_id => id, feature => body["feature_label"].clone(), requester => user.full_name, next_url => next.unwrap_or_default()},
    ))
}

pub async fn monitor(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Response> {
    if !user.is_programmer_roxwood() {
        return Ok(error(StatusCode::FORBIDDEN, "Status antrean AI tidak dapat dimuat."));
    }
    let mut counts = json!({"queued":0,"running":0,"completed":0,"failed":0});
    for r in db::query!("SELECT status,count(*) AS n FROM system_ai_request_queue GROUP BY status")
        .select()
        .await?
    {
        let status: String = r.try_get("status")?;
        counts[status] = json!(r.try_get::<i64>("n")?);
    }
    let entries = |status: &'static str| async move {
        let rows = db::query!("SELECT coalesce(nullif(u.full_name,''),'Pengguna') AS requester,q.feature_label,q.references_json,coalesce(q.started_at,q.queued_at)::text AS time FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id=q.requester_id WHERE q.status={status} ORDER BY coalesce(q.started_at,q.queued_at),q.id")
            .select().await?;
        let mut out = Vec::new();
        for r in rows {
            let label: String = r.try_get("feature_label")?;
            let refs: String = r.try_get("references_json")?;
            let refs: Value = serde_json::from_str(&refs).unwrap_or_default();
            let detail = if label.to_lowercase().contains("rekam medis") {
                refs["record_id"]
                    .as_i64()
                    .filter(|id| *id > 0)
                    .map(|id| format!("Rekam medis #{id}"))
                    .unwrap_or_else(|| label.clone())
            } else {
                label.clone()
            };
            out.push(
                json!({"requester_name":r.try_get::<String>("requester")?,"feature_label":label,"task_detail":detail,
                (if status=="running" {"started_at"} else {"queued_at"}):r.try_get::<String>("time")?}),
            );
        }
        Ok::<_, laravel::Error>(out)
    };
    let active = entries("running").await?;
    let mut queued = entries("queued").await?;
    queued.truncate(20);
    let max: i16 = db::query!("SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1")
        .select_one()
        .await?
        .map(|r| r.try_get::<i16>("ai_max_concurrent_requests"))
        .transpose()?
        .unwrap_or(1)
        .max(1);
    Ok(
        Json(json!({"ok":true,"available":true,"counts":counts,"active":active,"queued":queued,"max_concurrent":max}))
            .with_header("cache-control", "no-store"),
    )
}

fn safe_return(path: Option<&str>) -> Option<String> {
    let path = path?.trim();
    if path.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    let (route, _) = path.split_once('?').unwrap_or((path, ""));
    if !route.starts_with("/dashboard/")
        || !route.ends_with(".php")
        || route.contains("..")
        || !route.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b))
    {
        return None;
    }
    Some(path.to_owned())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Submission {
    job_type: String,
    references: Value,
    return_to: Option<String>,
}

pub async fn submit(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Valid(input): laravel::prelude::Valid<Submission>,
) -> laravel::Result<Response> {
    use crate::jobs::{interview_questions::PrepareInterview, medical_record_validation::ValidateMedicalRecord};
    use sha2::{Digest, Sha256};

    let actor = user.id as i32;
    let refs = input.references;
    let (kind, label, key, refs, target) = match input.job_type.as_str() {
        "candidate_interview_prepare" => {
            let applicant = refs["applicant_id"]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or_default();
            if applicant <= 0 || refs["hr_id"].as_i64() != Some(i64::from(actor)) {
                return Ok(error(StatusCode::BAD_REQUEST, "Rujukan kandidat tidak valid."));
            }
            let access = crate::http::middleware::dashboard_access::Access::load(&user).await?;
            if !access.permits("recruitment-candidates") {
                return Ok(error(StatusCode::FORBIDDEN, "Akses kandidat tidak diizinkan."));
            }
            let candidate = db::query!("SELECT recruitment_type FROM medical_applicants WHERE id={applicant} AND status='interview' AND NOT EXISTS (SELECT 1 FROM applicant_interview_results WHERE applicant_id={applicant} AND is_locked=1)")
                .select_one().await?;
            let Some(candidate) = candidate else {
                return Ok(error(
                    StatusCode::BAD_REQUEST,
                    "Kandidat tidak tersedia untuk interview.",
                ));
            };
            let recruitment: Option<String> = candidate.try_get("recruitment_type")?;
            if recruitment.as_deref() == Some("assistant_manager") && !access.permits("assistant-manager-candidates") {
                return Ok(error(StatusCode::FORBIDDEN, "Akses kandidat tidak diizinkan."));
            }
            (
                "candidate_interview_prepare",
                "Persiapan interview kandidat",
                format!("candidate_interview:{applicant}:{actor}"),
                json!({"applicant_id":applicant,"hr_id":actor,"interviewer_id":actor,"recruitment_type":recruitment}),
                applicant,
            )
        }
        "medical_record_validation" => {
            let record = refs["record_id"]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or_default();
            if record <= 0 || refs["requester_id"].as_i64() != Some(i64::from(actor)) {
                return Ok(error(StatusCode::BAD_REQUEST, "Rekam medis tidak valid."));
            }
            let allowed = db::query!("SELECT r.id FROM medical_records r JOIN user_rh a ON a.id={actor} LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by WHERE r.id={record} AND a.is_active=1 AND a.is_verified=1 AND (lower(replace(coalesce(a.division,''),' ','')) IN ('medicalaffair','executive','secretary','forensic') OR lower(trim(a.full_name)) IN ('programmer roxwood','dr. programmer roxwood')) AND lower(coalesce(a.unit_code,'roxwood'))=lower(coalesce(d.unit_code,c.unit_code,'roxwood')) AND coalesce(r.visibility_scope,'standard')='standard' AND r.created_at>=((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date-7)")
                .select_one().await?;
            if allowed.is_none() {
                return Ok(error(StatusCode::NOT_FOUND, "Rekam medis tidak tersedia."));
            }
            (
                "medical_record_validation",
                "Validasi awal rekam medis",
                format!("medical-record-validation-v2:{record}"),
                json!({"record_id":record,"requester_id":actor}),
                record,
            )
        }
        _ => return Ok(error(StatusCode::BAD_REQUEST, "Jenis pekerjaan tidak dikenali.")),
    };
    let hash = Sha256::digest(key.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut refs = refs;
    if let Some(path) = safe_return(input.return_to.as_deref()) {
        refs["return_to"] = json!(path);
    }
    let refs = refs.to_string();
    let queued = db::transaction(async |tx| {
        db::query!(tx,"SELECT pg_advisory_xact_lock(875321905)").statement().await?;
        let existing = db::query!(tx,"SELECT id,status,requester_id FROM system_ai_request_queue WHERE active_dedupe_key={hash} LIMIT 1").select_one().await?;
        if let Some(row) = existing {
            if row.try_get::<i32>("requester_id")? != actor { return Ok(Err("Pekerjaan serupa sedang diproses.")); }
            return Ok(Ok((row.try_get::<i64>("id")?,row.try_get::<String>("status")?,true)));
        }
        let settings = db::query!(tx,"SELECT is_enabled,ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1").select_one().await?;
        let Some(settings) = settings else { return Ok(Err("AI sedang nonaktif.")); };
        if settings.try_get::<i16>("is_enabled")?!=1 { return Ok(Err("AI sedang nonaktif.")); }
        let count: i64 = db::query!(tx,"SELECT count(*) AS n FROM system_ai_request_queue WHERE status='queued'").select_one().await?.unwrap().try_get("n")?;
        if count>=i64::from(settings.try_get::<i32>("ai_max_queue_size")?.max(1)) { return Ok(Err("Antrean AI penuh.")); }
        let row = db::query!(tx,"INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ({kind},{actor},{label},jsonb_set({refs}::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text,{hash},{hash}) RETURNING id")
            .select_one().await?.unwrap();
        Ok(Ok((row.try_get::<i64>("id")?,"queued".to_owned(),false)))
    }).await?;
    let (id, status, reused) = match queued {
        Ok(result) => result,
        Err(message) => return Ok(error(StatusCode::TOO_MANY_REQUESTS, message)),
    };
    if !reused {
        let dispatched = if kind == "candidate_interview_prepare" {
            (PrepareInterview {
                request_id: id,
                applicant_id: target,
                interviewer_id: actor,
            })
            .dispatch()
            .on_queue("interviews")
            .await
        } else {
            (ValidateMedicalRecord {
                request_id: id,
                record_id: target,
                actor_id: actor,
            })
            .dispatch()
            .on_queue("interviews")
            .await
        };
        if dispatched.is_err() {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={id}").statement().await?;
            return Ok(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Permintaan AI tidak dapat dimasukkan ke antrean.",
            ));
        }
    }
    Ok(Json(json!({"ok":true,"job_id":id,"status":status,"reused":reused,"wait_url":format!("/dashboard/ai_queue_wait.php?job_id={id}")})).with_header("cache-control","no-store"))
}

pub async fn work(Authenticated(_user): Authenticated<UserRh>) -> laravel::Result<Response> {
    use crate::jobs::{
        ai_connection_test::TestAiConnection,
        birthday_messages::SendBirthdayMessage,
        interview_questions::PrepareInterview,
        medical_record_validation::ValidateMedicalRecord,
        roxy_response::GenerateRoxyResponse,
        training_groups::{GenerateGroupIdentities, GenerateTrainingGroups},
        work_anniversaries::GenerateWorkAnniversary,
    };
    let row = db::query!(r#"SELECT q.id,q.job_type,q.requester_id,q.references_json
        FROM system_ai_request_queue q WHERE q.status='queued'
        AND q.job_type IN ('roxy_chat','ai_connection_test','candidate_interview_prepare','medical_record_validation','training_group_identity','training_group_generate','work_anniversary_generate','birthday_message')
        AND (SELECT count(*) FROM system_ai_request_queue WHERE status='running')
          < greatest(1,coalesce((SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1),1))
        ORDER BY q.queued_at,q.id LIMIT 1"#).select_one().await?;
    let Some(row) = row else {
        return Ok(Json(json!({"ok":true,"status":"idle"})).with_header("cache-control", "no-store"));
    };
    let id: i64 = row.try_get("id")?;
    let actor: i32 = row.try_get("requester_id")?;
    let kind: String = row.try_get("job_type")?;
    let raw: String = row.try_get("references_json")?;
    let refs: Value = serde_json::from_str(&raw).unwrap_or_default();
    let number = |key: &str| {
        refs[key]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| *n > 0)
    };
    let result = match kind.as_str() {
        "roxy_chat" => (GenerateRoxyResponse { request_id: id }).handle().await,
        "ai_connection_test" => (TestAiConnection { request_id: id }).handle().await,
        "training_group_generate" => (GenerateTrainingGroups { request_id: id }).handle().await,
        "candidate_interview_prepare" if number("applicant_id").is_some() => {
            (PrepareInterview {
                request_id: id,
                applicant_id: number("applicant_id").unwrap(),
                interviewer_id: actor,
            })
            .handle()
            .await
        }
        "medical_record_validation" if number("record_id").is_some() => {
            (ValidateMedicalRecord {
                request_id: id,
                record_id: number("record_id").unwrap(),
                actor_id: actor,
            })
            .handle()
            .await
        }
        "work_anniversary_generate" if number("user_id").is_some() && number("year").is_some() => {
            (GenerateWorkAnniversary {
                request_id: id,
                user_id: number("user_id").unwrap(),
                year: number("year").unwrap(),
            })
            .handle()
            .await
        }
        "birthday_message" if number("user_id").is_some() && refs["date_key"].as_str().is_some() => {
            (SendBirthdayMessage {
                request_id: id,
                user_id: number("user_id").unwrap(),
                date_key: refs["date_key"].as_str().unwrap().to_owned(),
            })
            .handle()
            .await
        }
        "training_group_identity" if refs["unit"].as_str().is_some() && number("batch").is_some() => {
            let groups = refs["groups"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_i64().and_then(|n| i32::try_from(n).ok()))
                .collect();
            (GenerateGroupIdentities {
                request_id: id,
                actor,
                unit: refs["unit"].as_str().unwrap().to_owned(),
                batch: number("batch").unwrap(),
                groups,
            })
            .handle()
            .await
        }
        _ => {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Referensi pekerjaan tidak valid.' WHERE id={id} AND status='queued'").statement().await?;
            return Ok(Json(json!({"ok":true,"status":"processed"})).with_header("cache-control", "no-store"));
        }
    };
    if result.is_err() {
        return Ok(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Worker belum dapat memproses antrean.",
        ));
    }
    Ok(Json(json!({"ok":true,"status":"processed"})).with_header("cache-control", "no-store"))
}
