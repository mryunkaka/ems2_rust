use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::forensic_access::{Permissions, permissions};
use crate::models::UserRh;

#[derive(Serialize)]
struct Item {
    id: i64,
    code: Option<String>,
    title: String,
    date: Option<String>,
    status: Option<String>,
    detail: Option<String>,
    notes: Option<String>,
    extra: Option<String>,
    level: Option<String>,
    reference: Option<String>,
    linked: Option<i64>,
    person: Option<i64>,
    owner: Option<i32>,
    related_label: Option<String>,
    person_label: Option<String>,
    history: Vec<Activity>,
}

#[derive(Serialize)]
struct Activity {
    action: String,
    actor: Option<String>,
    notes: Option<String>,
    date: String,
}

fn log_resource(kind: &str) -> Option<&'static str> {
    match kind {
        "patients" => Some("private_patients"),
        "visum" => Some("visum_results"),
        "archive" => Some("archive"),
        _ => None,
    }
}

#[derive(Serialize)]
struct OptionItem {
    patient_id: Option<i64>,
    id: i64,
    label: String,
}

#[derive(Serialize)]
struct Rights {
    create: bool,
    edit: bool,
    delete: bool,
}

fn rights(p: &Permissions, kind: &str) -> Option<(bool, bool, Rights)> {
    match kind {
        "medical" if p.can_view_all || p.can_view_own => Some((
            p.can_view_all,
            p.can_view_own,
            Rights {
                create: p.can_create,
                edit: p.can_edit,
                delete: p.can_delete,
            },
        )),
        "patients" if p.can_view_private_patients => Some((
            p.patients_view_all,
            p.patients_view_own,
            Rights {
                create: p.patients_create,
                edit: p.patients_edit,
                delete: p.patients_delete,
            },
        )),
        "visum" if p.can_view_visum_results => Some((
            p.visum_view_all,
            p.visum_view_own,
            Rights {
                create: p.visum_create,
                edit: p.visum_edit,
                delete: p.visum_delete,
            },
        )),
        "archive" if p.can_view_archive => Some((
            p.archive_view_all,
            p.archive_view_own,
            Rights {
                create: p.archive_create,
                edit: p.archive_edit,
                delete: p.archive_delete,
            },
        )),
        _ => None,
    }
}

async fn access(user: &UserRh, kind: &str) -> laravel::Result<(bool, bool, Rights)> {
    let p = permissions(user).await?;
    let Some((all, own, r)) = rights(&p, kind) else {
        laravel::abort!(403);
    };
    if !all && !own {
        laravel::abort!(403);
    }
    Ok((all, own, r))
}

#[laravel::query]
pub struct RecordFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    page: Option<i64>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Params(kind): Params<String>,
    Query(filters): Query<RecordFilters>,
) -> laravel::Result<Page> {
    let (all, own, rights) = access(&user, &kind).await?;
    let search = filters.search.unwrap_or_default();
    let from = filters.from.unwrap_or_default();
    let to = filters.to.unwrap_or_default();
    let pattern = format!("%{}%", search.trim());
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let offset = (page - 1) * 25;
    let default_period = search.trim().is_empty() && from.is_empty() && to.is_empty();
    let rows=match kind.as_str() {
        "medical"=>db::query!(r#"SELECT r.id::bigint,r.record_code AS code,coalesce(r.patient_name,'—') AS title,
            r.created_at::date::text AS date,COALESCE(NULLIF(r.remote_operation_name,''),r.jenis_operasi) AS detail,r.operasi_type AS level,
            d.full_name AS person_label,r.patient_occupation AS extra,count(*) OVER() AS total_count,
            r.doctor_id::bigint AS person,r.created_by AS owner
            FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
            WHERE r.visibility_scope='forensic_private' AND ({all} OR ({own} AND r.created_by={user.id}::bigint))
              AND (NOT {default_period} OR (r.created_at >= (date_trunc('day', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - interval '6 days')
                  AND r.created_at < date_trunc('day', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '1 day'))
              AND (CAST({from} AS text) = '' OR r.created_at >= CAST(NULLIF({from},'') AS date))
              AND (CAST({to} AS text) = '' OR r.created_at < CAST(NULLIF({to},'') AS date) + interval '1 day')
              AND (trim({search}) = '' OR r.patient_name ILIKE {pattern} OR r.patient_occupation ILIKE {pattern}
                OR r.patient_citizen_id ILIKE {pattern} OR r.record_code ILIKE {pattern} OR r.jenis_operasi ILIKE {pattern}
                OR r.remote_operation_name ILIKE {pattern} OR d.full_name ILIKE {pattern}
                OR EXISTS (SELECT 1 FROM effective_medical_record_assistants a JOIN user_rh u ON u.id=a.assistant_user_id
                    WHERE a.medical_record_id=r.id AND u.full_name ILIKE {pattern})
                OR EXISTS (SELECT 1 FROM medical_record_unlinked_assistants a WHERE a.medical_record_id=r.id AND a.full_name ILIKE {pattern}))
            ORDER BY r.id DESC LIMIT 25 OFFSET {offset}"#).select().await?,
        "patients"=>db::query!(r#"SELECT id,case_code AS code,patient_name AS title,incident_date::text AS date,status,
            case_type AS detail,notes,incident_location AS extra,confidentiality_level AS level,
            medical_record_no AS reference,medical_record_id::bigint AS linked,created_by AS owner,count(*) OVER() AS total_count
            FROM forensic_private_patients WHERE ({all} OR ({own} AND created_by={user.id}::bigint))
              AND (trim({search})='' OR case_code ILIKE {pattern} OR patient_name ILIKE {pattern}
                OR medical_record_no ILIKE {pattern} OR case_type ILIKE {pattern} OR incident_location ILIKE {pattern}
                OR status ILIKE {pattern} OR confidentiality_level ILIKE {pattern} OR notes ILIKE {pattern})
            ORDER BY incident_date DESC,id DESC LIMIT 25 OFFSET {offset}"#).select().await?,
        "visum"=>db::query!(r#"SELECT v.id,v.visum_code AS code,p.patient_name AS title,v.examination_date::text AS date,
            v.status,v.requesting_party AS detail,v.finding_summary AS notes,v.conclusion_text AS extra,
            v.recommendation_text AS level,v.private_patient_id AS linked,v.doctor_user_id::bigint AS person,
            v.created_by AS owner,p.case_code AS related_label,u.full_name AS person_label,count(*) OVER() AS total_count
            FROM forensic_visum_results v JOIN forensic_private_patients p ON p.id=v.private_patient_id
            LEFT JOIN user_rh u ON u.id=v.doctor_user_id WHERE ({all} OR ({own} AND v.created_by={user.id}::bigint))
              AND (trim({search})='' OR v.visum_code ILIKE {pattern} OR p.case_code ILIKE {pattern}
                OR p.patient_name ILIKE {pattern} OR u.full_name ILIKE {pattern} OR v.requesting_party ILIKE {pattern}
                OR v.status ILIKE {pattern} OR v.finding_summary ILIKE {pattern} OR v.conclusion_text ILIKE {pattern} OR v.recommendation_text ILIKE {pattern})
            ORDER BY v.examination_date DESC,v.id DESC LIMIT 25 OFFSET {offset}"#).select().await?,
        "archive"=>db::query!(r#"SELECT a.id,a.archive_code AS code,a.archive_title AS title,a.retention_until::text AS date,
            a.status,a.document_type AS detail,a.notes,a.private_patient_id AS linked,a.visum_result_id AS person,
            a.created_by AS owner,p.case_code AS related_label,v.visum_code AS person_label,count(*) OVER() AS total_count
            FROM forensic_archives a LEFT JOIN forensic_private_patients p ON p.id=a.private_patient_id
            LEFT JOIN forensic_visum_results v ON v.id=a.visum_result_id
            WHERE ({all} OR ({own} AND a.created_by={user.id}::bigint))
              AND (trim({search})='' OR a.archive_code ILIKE {pattern} OR a.archive_title ILIKE {pattern}
                OR a.document_type ILIKE {pattern} OR p.case_code ILIKE {pattern} OR v.visum_code ILIKE {pattern}
                OR a.status ILIKE {pattern} OR a.notes ILIKE {pattern})
            ORDER BY a.created_at DESC,a.id DESC LIMIT 25 OFFSET {offset}"#).select().await?,
        _=>{laravel::abort!(404);}
    };
    let total = rows
        .first()
        .map(|row| row.try_get::<i64>("total_count"))
        .transpose()?
        .unwrap_or_default();
    let mut items = rows
        .into_iter()
        .map(|r| -> laravel::Result<Item> {
            let get = |key: &str| r.try_get::<Option<String>>(key).unwrap_or(None);
            Ok(Item {
                id: r.try_get("id")?,
                code: get("code"),
                title: r.try_get("title")?,
                date: get("date"),
                status: get("status"),
                detail: get("detail"),
                notes: get("notes"),
                extra: get("extra"),
                level: get("level"),
                reference: get("reference"),
                linked: r.try_get::<Option<i64>>("linked").unwrap_or(None),
                person: r.try_get::<Option<i64>>("person").unwrap_or(None),
                owner: r.try_get("owner")?,
                related_label: get("related_label"),
                person_label: get("person_label"),
                history: Vec::new(),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let history_visible = crate::http::handlers::forensic_access::can_view_history(&user).await?;
    if let Some(resource) = log_resource(&kind).filter(|_| history_visible) {
        let logs = db::query!("SELECT medical_record_id,action,actor_name_snapshot,notes,to_char(created_at,'DD/MM/YYYY HH24:MI') AS date FROM forensic_private_record_logs WHERE resource_type={resource} ORDER BY created_at DESC,id DESC")
            .select().await?;
        let mut by_id: std::collections::HashMap<i64, Vec<Activity>> = std::collections::HashMap::new();
        for log in logs {
            let id = i64::from(log.try_get::<i32>("medical_record_id")?);
            by_id.entry(id).or_default().push(Activity {
                action: log.try_get("action")?,
                actor: log.try_get("actor_name_snapshot")?,
                notes: log.try_get("notes")?,
                date: log.try_get("date")?,
            });
        }
        for item in &mut items {
            item.history = by_id.remove(&item.id).unwrap_or_default();
        }
    }
    let p = permissions(&user).await?;
    let (pa, po) = (p.patients_view_all, p.patients_view_own);
    let patients = if kind == "visum" || kind == "archive" {
        db::query!("SELECT id,case_code||' · '||patient_name AS label FROM forensic_private_patients WHERE {p.can_view_private_patients} AND ({pa} OR ({po} AND created_by={user.id}::bigint)) ORDER BY id DESC").select().await?
    } else {
        Vec::new()
    };
    let patients = patients
        .into_iter()
        .map(|r| -> laravel::Result<OptionItem> {
            Ok(OptionItem {
                patient_id: None,
                id: r.try_get("id")?,
                label: r.try_get("label")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let (va, vo) = (p.visum_view_all, p.visum_view_own);
    let visums = if kind == "archive" {
        db::query!("SELECT id,private_patient_id::bigint AS patient_id,visum_code AS label FROM forensic_visum_results WHERE {p.can_view_visum_results} AND ({va} OR ({vo} AND created_by={user.id}::bigint)) ORDER BY id DESC").select().await?
    } else {
        Vec::new()
    };
    let visums = visums
        .into_iter()
        .map(|r| -> laravel::Result<OptionItem> {
            Ok(OptionItem {
                patient_id: r.try_get("patient_id")?,
                id: r.try_get("id")?,
                label: r.try_get("label")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let doctors=db::query!("SELECT id,full_name AS label FROM user_rh WHERE is_active=1 AND position IN ('general_practitioner','specialist') ORDER BY full_name").select().await?
        .into_iter().map(|r| -> laravel::Result<OptionItem> {Ok(OptionItem{patient_id:None,id:r.try_get::<i32>("id")? as i64,label:r.try_get("label")?})}).collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "ForensicRecords",
        props! {items,kind,rights,patients,visums,doctors,history_visible,search,from,to,default_period,page,total},
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RecordInput {
    #[validate(required, max_length(180))]
    title: String,
    #[validate(max_length(180))]
    detail: Option<String>,
    #[validate(max_length(10000))]
    notes: Option<String>,
    #[validate(max_length(10000))]
    extra: Option<String>,
    #[validate(max_length(10000))]
    level: Option<String>,
    #[validate(date)]
    date: Option<String>,
    #[validate(required, max_length(30))]
    status: String,
    linked: Option<i64>,
    person: Option<i64>,
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Params(kind): Params<String>,
    Valid(form): Valid<RecordInput>,
) -> laravel::Result<Redirect> {
    save(&user, &kind, None, form).await
}
pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
    Valid(form): Valid<RecordInput>,
) -> laravel::Result<Redirect> {
    save(&user, &kind, Some(id), form).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct StatusInput {
    #[validate(required, max_length(30))]
    status: String,
}

pub async fn update_status(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
    Valid(form): Valid<StatusInput>,
) -> laravel::Result<Redirect> {
    status_for(&user, &kind, id, form.status).await
}

async fn status_for(user: &UserRh, kind: &str, id: i64, status: String) -> laravel::Result<Redirect> {
    let (all, own, rights) = access(user, kind).await?;
    let Some(resource) = log_resource(kind) else {
        laravel::abort!(404);
    };
    if !rights.edit {
        laravel::abort!(403);
    }
    if !writable(user, kind, id, all, own).await? {
        laravel::abort!(404);
    }
    let valid = match kind {
        "patients" => matches!(status.as_str(), "draft" | "active" | "closed" | "archived"),
        "visum" => matches!(status.as_str(), "draft" | "issued" | "revised" | "archived"),
        "archive" => matches!(status.as_str(), "stored" | "sealed" | "released"),
        _ => false,
    };
    if !valid {
        invalid!(status => "Status tidak valid.");
    }
    let notes = format!("Status diubah menjadi {}.", status);
    db::transaction(async |tx| {
        match kind {
            "patients" => db::query!(tx, "UPDATE forensic_private_patients SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE id={id}").statement().await?,
            "visum" => db::query!(tx, "UPDATE forensic_visum_results SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE id={id}").statement().await?,
            "archive" => db::query!(tx, "UPDATE forensic_archives SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE id={id}").statement().await?,
            _ => { laravel::abort!(404); }
        };
        db::query!(tx, "INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,{kind},{id},'edit')").statement().await?;
        db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot,notes) VALUES ({id}::integer,{resource},'edited',{user.id}::bigint,{user.full_name},{notes})").statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to(format!("/dashboard/forensic/{kind}")).with("status", "Status diperbarui."))
}

async fn writable(user: &UserRh, kind: &str, id: i64, all: bool, own: bool) -> laravel::Result<bool> {
    Ok(match kind {
        "patients" => db::query!(
            "SELECT id FROM forensic_private_patients WHERE id={id} AND ({all} OR ({own} AND created_by={user.id}::bigint))"
        )
        .select_one()
        .await?
        .is_some(),
        "visum" => db::query!(
            "SELECT id FROM forensic_visum_results WHERE id={id} AND ({all} OR ({own} AND created_by={user.id}::bigint))"
        )
        .select_one()
        .await?
        .is_some(),
        "archive" => {
            db::query!("SELECT id FROM forensic_archives WHERE id={id} AND ({all} OR ({own} AND created_by={user.id}::bigint))")
                .select_one()
                .await?
                .is_some()
        }
        _ => false,
    })
}

async fn visible_patient(user: &UserRh, id: i64, p: &Permissions) -> laravel::Result<bool> {
    Ok(db::query!("SELECT id FROM forensic_private_patients WHERE id={id} AND {p.can_view_private_patients} AND ({p.patients_view_all} OR ({p.patients_view_own} AND created_by={user.id}::bigint))")
        .select_one().await?.is_some())
}

async fn save(user: &UserRh, kind: &str, id: Option<i64>, form: RecordInput) -> laravel::Result<Redirect> {
    let (all, own, r) = access(user, kind).await?;
    if (id.is_none() && !r.create) || (id.is_some() && !r.edit) {
        laravel::abort!(403);
    }
    if let Some(id) = id {
        if !writable(user, kind, id, all, own).await? {
            laravel::abort!(404);
        }
    }
    let valid = match kind {
        "patients" => {
            matches!(form.status.as_str(), "draft" | "active" | "closed" | "archived")
                && matches!(form.level.as_deref(), Some("restricted" | "confidential" | "sealed"))
                && form.date.is_some()
                && form.detail.as_deref().is_some_and(|v| !v.trim().is_empty())
                && form.extra.as_deref().is_some_and(|v| !v.trim().is_empty())
        }
        "visum" => {
            matches!(form.status.as_str(), "draft" | "issued" | "revised" | "archived")
                && form.date.is_some()
                && form.detail.as_deref().is_some_and(|v| !v.trim().is_empty())
                && form.notes.as_deref().is_some_and(|v| !v.trim().is_empty())
        }
        "archive" => {
            !form.title.trim().is_empty()
                && matches!(form.status.as_str(), "stored" | "sealed" | "released")
                && form.detail.as_deref().is_some_and(|v| !v.trim().is_empty())
        }
        _ => {
            laravel::abort!(403);
        }
    };
    if !valid {
        invalid!(status => "Lengkapi data dan status sesuai jenis arsip.");
    }
    let p = permissions(user).await?;
    if kind == "patients" && id.is_none() {
        let Some(record) = form.linked else {
            invalid!(linked => "Pilih rekam medis private.");
        };
        let found=db::query!("SELECT id FROM medical_records WHERE id={record} AND visibility_scope='forensic_private' AND ({p.can_view_all} OR ({p.can_view_own} AND created_by={user.id}::bigint))").select_one().await?;
        if found.is_none() {
            laravel::abort!(403);
        }
    }
    if kind == "visum" || kind == "archive" {
        if kind == "archive" && form.linked.is_none() && form.person.is_none() {
            invalid!(linked => "Arsip harus terkait ke kasus atau hasil visum.");
        }
        if let Some(patient) = form.linked {
            if !visible_patient(user, patient, &p).await? {
                laravel::abort!(403);
            }
        } else if kind == "visum" {
            invalid!(linked => "Pilih pasien private.");
        }
        if kind == "visum" {
            let Some(doctor) = form.person else {
                invalid!(person => "Pilih dokter pemeriksa.");
            };
            let exists=db::query!("SELECT id FROM user_rh WHERE id={doctor} AND is_active=1 AND position IN ('general_practitioner','specialist')").select_one().await?;
            if exists.is_none() {
                invalid!(person => "Dokter tidak ditemukan.");
            }
        } else if let Some(visum) = form.person {
            let exists=db::query!("SELECT id FROM forensic_visum_results WHERE id={visum} AND {p.can_view_visum_results} AND ({p.visum_view_all} OR ({p.visum_view_own} AND created_by={user.id}::bigint)) AND ({form.linked}::bigint IS NULL OR private_patient_id={form.linked})").select_one().await?;
            if exists.is_none() {
                invalid!(person => "Visum tidak sesuai dengan pasien atau izin akses.");
            }
        }
    }
    let code = db::query!("SELECT to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD-HH24MISS')||'-'||upper(substr(replace(gen_random_uuid()::text,'-',''),1,4)) AS code")
        .select_one()
        .await?
        .unwrap()
        .try_get::<String>("code")?;
    let code = format!(
        "{}-{code}",
        match kind {
            "patients" => "FCP",
            "visum" => "FVR",
            _ => "FAR",
        }
    );
    let changed=db::transaction(async |tx| {
        let row=match (kind,id) {
            ("patients",None)=>db::query!(tx,r#"INSERT INTO forensic_private_patients
                (case_code,patient_name,medical_record_no,medical_record_id,identity_number,birth_date,gender,case_type,incident_date,incident_location,confidentiality_level,status,notes,created_by)
                SELECT {code},btrim(patient_name),
                    coalesce(nullif(btrim(record_code),''),'MR-'||lpad(id::text,greatest(6,length(id::text)),'0')),
                    id,nullif(btrim(patient_citizen_id),''),patient_dob,
                    CASE lower(coalesce(patient_gender,'')) WHEN 'male' THEN 'male' WHEN 'laki-laki' THEN 'male'
                        WHEN 'female' THEN 'female' WHEN 'perempuan' THEN 'female' ELSE 'unknown' END,
                    {form.detail},{form.date}::date,{form.extra},{form.level},{form.status},{form.notes},{user.id}::bigint
                FROM medical_records WHERE id={form.linked} AND visibility_scope='forensic_private'
                    AND nullif(btrim(patient_name),'') IS NOT NULL RETURNING id"#).select_one().await?,
            ("patients",Some(id))=>db::query!(tx,"UPDATE forensic_private_patients SET case_type={form.detail},incident_date={form.date}::date,incident_location={form.extra},confidentiality_level={form.level},status={form.status},notes={form.notes},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE id={id} RETURNING id").select_one().await?,
            ("visum",None)=>db::query!(tx,"INSERT INTO forensic_visum_results (visum_code,private_patient_id,doctor_user_id,examination_date,requesting_party,finding_summary,conclusion_text,recommendation_text,status,created_by) VALUES ({code},{form.linked},{form.person},{form.date}::date,{form.detail},{form.notes},{form.extra},{form.level},{form.status},{user.id}::bigint) RETURNING id").select_one().await?,
            ("visum",Some(id))=>db::query!(tx,"UPDATE forensic_visum_results SET private_patient_id={form.linked},doctor_user_id={form.person},examination_date={form.date}::date,requesting_party={form.detail},finding_summary={form.notes},conclusion_text={form.extra},recommendation_text={form.level},status={form.status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE id={id} RETURNING id").select_one().await?,
            ("archive",None)=>db::query!(tx,"INSERT INTO forensic_archives (archive_code,private_patient_id,visum_result_id,archive_title,document_type,retention_until,status,notes,created_by) VALUES ({code},{form.linked},{form.person},{form.title},{form.detail},{form.date}::date,{form.status},{form.notes},{user.id}::bigint) RETURNING id").select_one().await?,
            ("archive",Some(id))=>db::query!(tx,"UPDATE forensic_archives SET private_patient_id={form.linked},visum_result_id={form.person},archive_title={form.title},document_type={form.detail},retention_until={form.date}::date,status={form.status},notes={form.notes},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE id={id} RETURNING id").select_one().await?,
            _=>{return Ok(false);}
        };
        let Some(row)=row else {return Ok(false);};
        let resource:i64=row.try_get("id")?;
        let action=if id.is_some() {"update"} else {"create"};
        db::query!(tx,"INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,{kind},{resource},{action})").statement().await?;
        let log_type = log_resource(kind).unwrap();
        let log_action = if id.is_some() { "edited" } else { "created" };
        db::query!(tx,"INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot) VALUES ({resource}::integer,{log_type},{log_action},{user.id}::bigint,{user.full_name})").statement().await?;
        Ok(true)
    }).await?;
    if !changed {
        laravel::abort!(404);
    }
    Ok(Redirect::to(format!("/dashboard/forensic/{kind}")).with("status", "Data forensik disimpan."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Redirect> {
    destroy_for(&user, &kind, id).await
}

async fn destroy_for(user: &UserRh, kind: &str, id: i64) -> laravel::Result<Redirect> {
    let (all, own, r) = access(user, kind).await?;
    if !r.delete {
        laravel::abort!(403);
    }
    if !writable(user, kind, id, all, own).await? {
        laravel::abort!(404);
    }
    let deleted=db::transaction(async |tx| {
        let row=match kind {
            "patients"=>db::query!(tx,"DELETE FROM forensic_private_patients WHERE id={id} AND NOT EXISTS (SELECT 1 FROM forensic_visum_results WHERE private_patient_id={id}) AND NOT EXISTS (SELECT 1 FROM forensic_archives WHERE private_patient_id={id}) RETURNING case_code||' ('||patient_name||')' AS label").select_one().await?,
            "visum"=>db::query!(tx,"DELETE FROM forensic_visum_results WHERE id={id} AND NOT EXISTS (SELECT 1 FROM forensic_archives WHERE visum_result_id={id}) RETURNING visum_code AS label").select_one().await?,
            "archive"=>db::query!(tx,"DELETE FROM forensic_archives WHERE id={id} RETURNING archive_code||' ('||archive_title||')' AS label").select_one().await?,
            _=>{return Ok(false);}
        };
        let Some(row) = row else {return Ok(false);};
        let label: String = row.try_get("label")?;
        let notes = format!("{label} dihapus.");
        db::query!(tx,"INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,{kind},{id},'delete')").statement().await?;
        let log_type = log_resource(kind).unwrap();
        db::query!(tx,"INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot,notes) VALUES ({id}::integer,{log_type},'deleted',{user.id}::bigint,{user.full_name},left({notes},255))").statement().await?;
        Ok(true)
    }).await?;
    if !deleted {
        invalid!(action => "Data masih dirujuk oleh visum atau arsip.");
    }
    Ok(Redirect::to(format!("/dashboard/forensic/{kind}")).with("status", "Data forensik dihapus."))
}

#[laravel::query]
pub struct MedicalSearch {
    q: Option<String>,
}

pub async fn search_private_medical(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Query(query): laravel::prelude::Query<MedicalSearch>,
) -> laravel::Result<laravel::prelude::Response> {
    use laravel::prelude::{IntoResponse, Json, StatusCode};
    use serde_json::json;

    let p = permissions(&user).await?;
    if !p.can_create {
        return Ok((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Akses Rekam Medis Private ditolak."})),
        )
            .into_response());
    }
    let q = query.q.unwrap_or_default();
    let q = q.trim().chars().take(100).collect::<String>();
    if q.chars().count() < 2 {
        return Ok(Json(json!([])).with_header("cache-control", "no-store").into_response());
    }
    let rows = db::query!("SELECT id,record_code,patient_name,patient_citizen_id,patient_dob::text AS patient_dob FROM medical_records WHERE visibility_scope='forensic_private' AND ({p.can_view_all} OR created_by={user.id}::bigint) AND (strpos(lower(coalesce(patient_name,'')),lower({q}))>0 OR strpos(lower(coalesce(patient_citizen_id,'')),lower({q}))>0 OR strpos(lower(coalesce(record_code,'')),lower({q}))>0) ORDER BY created_at DESC,id DESC LIMIT 10")
        .select().await?;
    let mut results = Vec::new();
    for r in rows {
        results.push(json!({"id":r.try_get::<i32>("id")?,"record_code":r.try_get::<Option<String>>("record_code")?,
            "patient_name":r.try_get::<Option<String>>("patient_name")?,"patient_citizen_id":r.try_get::<Option<String>>("patient_citizen_id")?,
            "patient_dob":r.try_get::<Option<String>>("patient_dob")?}));
    }
    Ok(Json(results).with_header("cache-control", "no-store").into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyForensicAction {
    #[validate(required, max_length(60))]
    action: String,
    case_id: Option<i64>,
    visum_id: Option<i64>,
    archive_id: Option<i64>,
    medical_record_id: Option<i64>,
    private_patient_id: Option<i64>,
    visum_result_id: Option<i64>,
    doctor_user_id: Option<i64>,
    #[validate(max_length(180))]
    case_type: Option<String>,
    #[validate(max_length(10000))]
    incident_location: Option<String>,
    #[validate(max_length(10000))]
    confidentiality_level: Option<String>,
    #[validate(max_length(10000))]
    incident_date: Option<String>,
    #[validate(max_length(10000))]
    examination_date: Option<String>,
    #[validate(max_length(10000))]
    retention_until: Option<String>,
    #[validate(max_length(180))]
    requesting_party: Option<String>,
    #[validate(max_length(10000))]
    finding_summary: Option<String>,
    #[validate(max_length(10000))]
    conclusion_text: Option<String>,
    #[validate(max_length(10000))]
    recommendation_text: Option<String>,
    #[validate(max_length(180))]
    archive_title: Option<String>,
    #[validate(max_length(180))]
    document_type: Option<String>,
    #[validate(max_length(10000))]
    notes: Option<String>,
    #[validate(max_length(30))]
    status: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyForensicAction>,
) -> laravel::Result<Redirect> {
    let action = form.action.as_str();
    if matches!(action, "save_private_patient" | "save_visum" | "save_archive") {
        let date = |value: Option<String>| value.filter(|v| !v.trim().is_empty());
        let (kind, input) = match action {
            "save_private_patient" => (
                "patients",
                RecordInput {
                    title: "Kasus forensik".into(),
                    detail: form.case_type,
                    notes: form.notes,
                    extra: form.incident_location,
                    level: Some(form.confidentiality_level.unwrap_or_else(|| "confidential".into())),
                    date: date(form.incident_date),
                    status: form.status.unwrap_or_else(|| "draft".into()),
                    linked: form.medical_record_id,
                    person: None,
                },
            ),
            "save_visum" => (
                "visum",
                RecordInput {
                    title: "Hasil visum".into(),
                    detail: form.requesting_party,
                    notes: form.finding_summary,
                    extra: form.conclusion_text,
                    level: form.recommendation_text,
                    date: date(form.examination_date),
                    status: form.status.unwrap_or_else(|| "draft".into()),
                    linked: form.private_patient_id,
                    person: form.doctor_user_id,
                },
            ),
            _ => (
                "archive",
                RecordInput {
                    title: form.archive_title.unwrap_or_default(),
                    detail: form.document_type,
                    notes: form.notes,
                    extra: None,
                    level: None,
                    date: date(form.retention_until),
                    status: form.status.unwrap_or_else(|| "stored".into()),
                    linked: form.private_patient_id.filter(|id| *id > 0),
                    person: form.visum_result_id.filter(|id| *id > 0),
                },
            ),
        };
        if input.title.trim().is_empty()
            || input.title.len() > 180
            || input
                .date
                .as_deref()
                .is_some_and(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err())
        {
            invalid!(action => "Judul atau tanggal tidak valid.");
        }
        return save(&user, kind, None, input).await;
    }
    let (kind, id, update) = match action {
        "update_case_status" => ("patients", form.case_id, true),
        "delete_private_patient" => ("patients", form.case_id, false),
        "update_visum_status" => ("visum", form.visum_id, true),
        "delete_visum" => ("visum", form.visum_id, false),
        "update_archive_status" => ("archive", form.archive_id, true),
        "delete_archive" => ("archive", form.archive_id, false),
        _ => {
            invalid!(action => "Aksi forensik tidak dikenal.");
        }
    };
    let Some(id) = id.filter(|id| *id > 0) else {
        invalid!(action => "ID data tidak valid.");
    };
    if update {
        let status = form.status.unwrap_or_else(|| {
            if kind == "archive" {
                "stored".into()
            } else {
                "draft".into()
            }
        });
        status_for(&user, kind, id, status).await
    } else {
        destroy_for(&user, kind, id).await
    }
}
