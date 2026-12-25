use laravel::auth::Authenticated;
use laravel::db::{self, AnyTransaction};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, OrAbort, Params, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
struct Record {
    id: i64,
    owner: String,
    code: Option<String>,
    title: String,
    category: Option<String>,
    reference: Option<String>,
    counterpart: Option<String>,
    date: Option<String>,
    time: Option<String>,
    status: Option<String>,
    notes: Option<String>,
    extra: Option<String>,
    scope: Option<String>,
    person: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RecordInput {
    #[validate(max_length(100))]
    code: Option<String>,
    #[validate(required, max_length(200))]
    title: String,
    #[validate(max_length(100))]
    category: Option<String>,
    #[validate(max_length(150))]
    reference: Option<String>,
    #[validate(max_length(150))]
    counterpart: Option<String>,
    #[validate(date)]
    date: Option<String>,
    time: Option<String>,
    #[validate(required, max_length(40))]
    status: String,
    #[validate(max_length(10000))]
    notes: Option<String>,
    #[validate(max_length(10000))]
    extra: Option<String>,
    #[validate(max_length(100))]
    scope: Option<String>,
    #[serde(default)]
    #[validate(max_items(10), max_kilobytes(10240))]
    attachments: Vec<UploadedFile>,
    #[validate(max_length(10000))]
    attachment_content: Option<String>,
    person: Option<i32>,
}

pub(super) async fn access(user: &UserRh) -> laravel::Result<(String, bool)> {
    let row = db::query!("SELECT division,position FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .or_abort(403)?;
    let division = row.try_get::<Option<String>>("division")?.unwrap_or_default();
    let position = row.try_get::<Option<String>>("position")?.unwrap_or_default();
    let Some(division) = resolved_division(&division, &position) else {
        laravel::abort!(403);
    };
    let division = division.to_owned();
    if !can_access(user, &division) {
        laravel::abort!(403);
    }
    let all = division == "Executive" && user.role == "Director";
    Ok((division, all))
}

pub(crate) fn resolved_division(division: &str, position: &str) -> Option<&'static str> {
    if division.trim().is_empty()
        && crate::http::handlers::promotion_requests::normalize_position(position) == "trainee"
    {
        return Some("Medis");
    }
    match crate::http::middleware::normalize_division(division).as_str() {
        "medis" => Some("Medis"),
        "executive" => Some("Executive"),
        "secretary" => Some("Secretary"),
        "human capital" => Some("Human Capital"),
        "human resource" => Some("Human Resource"),
        "disciplinary committee" => Some("Disciplinary Committee"),
        "general affair" => Some("General Affair"),
        "medical affair" => Some("Medical Affair"),
        "forensic" => Some("Forensic"),
        _ => None,
    }
}

pub(super) fn can_access(_user: &UserRh, division: &str) -> bool {
    matches!(
        crate::http::middleware::normalize_division(division).as_str(),
        "medis"
            | "executive"
            | "secretary"
            | "human capital"
            | "human resource"
            | "disciplinary committee"
            | "general affair"
            | "medical affair"
            | "forensic"
    )
}

fn validate_kind(kind: &str, form: &RecordInput) -> laravel::Result<()> {
    let valid = match kind {
        "files" => {
            matches!(form.status.as_str(), "draft" | "review" | "active" | "archived")
                && matches!(
                    form.category.as_deref(),
                    Some("proposal" | "cooperation" | "contract" | "report" | "other")
                )
        }
        "visits" => {
            matches!(
                form.status.as_str(),
                "scheduled" | "ongoing" | "completed" | "cancelled"
            ) && form.date.is_some()
        }
        "coordination" => {
            matches!(form.status.as_str(), "draft" | "scheduled" | "done" | "cancelled")
                && form.date.is_some()
                && matches!(
                    form.scope.as_deref(),
                    Some(
                        "All Divisi"
                            | "All Divisi Manajemen"
                            | "Medis"
                            | "Executive"
                            | "Secretary"
                            | "Human Capital"
                            | "Disciplinary Committee"
                            | "Human Resource"
                            | "General Affair"
                            | "Medical Affair"
                            | "Forensic"
                    )
                )
        }
        "confidential" => {
            matches!(form.status.as_str(), "logged" | "sealed" | "distributed" | "archived")
                && matches!(form.category.as_deref(), Some("incoming" | "outgoing"))
                && matches!(form.scope.as_deref(), Some("confidential" | "secret" | "top_secret"))
                && form.date.is_some()
        }
        _ => {
            laravel::abort!(404);
        }
    };
    if !valid {
        invalid!(status => "Jenis atau status data tidak sesuai.");
    }
    let present = |s: &Option<String>| s.as_deref().is_some_and(|v| !v.trim().is_empty());
    if matches!(kind, "files" | "confidential")
        && (!present(&form.reference) || !present(&form.counterpart) || form.date.is_none())
    {
        invalid!(reference => "Nomor referensi, pihak terkait, dan tanggal wajib diisi.");
    }
    if kind == "visits"
        && (!present(&form.extra) || !present(&form.scope) || form.person.is_none() || form.time.is_none())
    {
        invalid!(extra => "Tujuan, lokasi, PIC, dan waktu kunjungan wajib diisi.");
    }
    if kind == "coordination" && (form.person.is_none() || form.time.is_none()) {
        invalid!(person => "Host dan waktu koordinasi wajib diisi.");
    }
    if form.time.as_deref().is_some_and(|s| {
        chrono::NaiveTime::parse_from_str(s, "%H:%M").is_err()
            || s.len() != 5
            || !s
                .bytes()
                .enumerate()
                .all(|(i, b)| if i == 2 { b == b':' } else { b.is_ascii_digit() })
    }) {
        invalid!(time => "Format waktu harus HH:MM.");
    }
    Ok(())
}

pub async fn index(Authenticated(user): Authenticated<UserRh>, Params(kind): Params<String>) -> laravel::Result<Page> {
    let (division, all) = access(&user).await?;
    let rows=match kind.as_str() {
        "files" => db::query!("SELECT t.id,t.owner_division AS owner,t.file_code AS code,t.title AS title,t.file_category AS category,t.reference_number AS reference,t.counterparty_name AS counterpart,t.document_date::text AS date,t.document_time::text AS time,t.status AS status,t.description AS notes,t.keywords AS extra,NULL AS scope,NULL AS person FROM secretary_file_records t WHERE ({all} OR lower(t.owner_division)=lower({division})) AND coalesce(t.keywords,'') NOT LIKE '%ga_cooperation_input%' ORDER BY t.id DESC LIMIT 2000").select().await?,
        "visits" => db::query!("SELECT t.id,t.owner_division AS owner,t.agenda_code AS code,t.visitor_name AS title,NULL AS category,NULL AS reference,t.origin_name AS counterpart,t.visit_date::text AS date,t.visit_time::text AS time,t.status AS status,t.notes AS notes,t.visit_purpose AS extra,t.location AS scope,t.pic_user_id AS person FROM secretary_visit_agendas t WHERE {all} OR lower(t.owner_division)=lower({division}) ORDER BY t.id DESC LIMIT 2000").select().await?,
        "coordination" => db::query!("SELECT t.id,t.owner_division AS owner,t.coordination_code AS code,t.title AS title,NULL AS category,NULL AS reference,NULL AS counterpart,t.coordination_date::text AS date,t.start_time::text AS time,t.status AS status,t.summary_notes AS notes,t.follow_up_notes AS extra,t.division_scope AS scope,t.host_user_id AS person FROM secretary_internal_coordinations t WHERE {all} OR lower(t.owner_division)=lower({division}) ORDER BY t.id DESC LIMIT 2000").select().await?,
        "confidential" => db::query!("SELECT t.id,t.owner_division AS owner,t.register_code AS code,t.subject AS title,t.letter_direction AS category,t.reference_number AS reference,t.counterparty_name AS counterpart,t.letter_date::text AS date,NULL AS time,t.status AS status,t.notes AS notes,NULL AS extra,t.confidentiality_level AS scope,NULL AS person FROM secretary_confidential_letters t WHERE {all} OR lower(t.owner_division)=lower({division}) ORDER BY t.id DESC LIMIT 2000").select().await?,
        _ => {laravel::abort!(404);}
    };
    let records = rows
        .into_iter()
        .map(|r| -> laravel::Result<Record> {
            Ok(Record {
                id: r.try_get("id")?,
                owner: r.try_get("owner")?,
                code: r.try_get("code")?,
                title: r.try_get("title")?,
                category: r.try_get("category")?,
                reference: r.try_get("reference")?,
                counterpart: r.try_get("counterpart")?,
                date: r.try_get("date")?,
                time: r.try_get("time")?,
                status: r.try_get("status")?,
                notes: r.try_get("notes")?,
                extra: r.try_get("extra")?,
                scope: r.try_get("scope")?,
                person: r.try_get("person")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let people=db::query!("SELECT id,full_name FROM user_rh WHERE is_active=1 AND lower(coalesce(unit_code,'roxwood'))=lower(coalesce((SELECT unit_code FROM user_rh WHERE id={user.id}::bigint),'roxwood')) ORDER BY full_name").select().await?
        .into_iter().map(|r| -> laravel::Result<Person> {Ok(Person{id:r.try_get("id")?,name:r.try_get("full_name")?})}).collect::<laravel::Result<Vec<_>>>()?;
    let attachments = attachments(&kind, &division, all).await?;
    let can_restore = matches!(user.role.as_str(), "Director" | "Vice Director");
    Ok(inertia::render(
        "SecretaryRecords",
        props! {records,kind,division,people,attachments,can_restore},
    ))
}

#[derive(Serialize)]
struct Person {
    id: i32,
    name: String,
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

async fn save(user: &UserRh, kind: &str, id: Option<i64>, mut input: RecordInput) -> laravel::Result<Redirect> {
    let content = input.attachment_content.take().filter(|s| !s.trim().is_empty());
    if content.is_none()
        && input.attachments.iter().any(|file| {
            let name = file.client_name().to_ascii_lowercase();
            [".jpg", ".jpeg", ".png", ".webp"].iter().any(|ext| name.ends_with(ext))
        })
    {
        invalid!(attachment_content => "Isi dokumen wajib diketik untuk lampiran foto.");
    }
    let (division, all) = validate_record(user, kind, &input).await?;
    if let ("files", Some(id)) = (kind, id) {
        if linked_cooperation_record(id, &division, all).await? {
            laravel::abort!(409, "Kelola arsip ini melalui Input Kerja Sama.");
        }
    }
    let mut attachments = Vec::new();
    let result = async {
        for file in std::mem::take(&mut input.attachments) {
            attachments.push(prepare_attachment(file, content.clone()).await?);
        }
        db::transaction(async |tx| {
            let record_id = save_record_in(tx, user, kind, id, &input, &division, all).await?;
            for attachment in &attachments {
                insert_attachment(tx, kind, record_id, attachment).await?;
            }
            Ok(())
        })
        .await
    }
    .await;
    if result.is_err() {
        let disk = storage::disk("local")?;
        for attachment in &attachments {
            let _ = disk.delete(&attachment.path).await;
        }
    }
    result?;
    Ok(Redirect::to(format!("/dashboard/secretary/{kind}")).with("status", "Data sekretariat disimpan."))
}

async fn linked_cooperation_record(id: i64, division: &str, all: bool) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT r.id FROM secretary_file_records r
      WHERE r.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))
        AND r.file_category='cooperation'
        AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))
        AND EXISTS(SELECT 1 FROM general_affair_cooperation_inputs i WHERE i.code=r.file_code)"
    )
    .select_one()
    .await?
    .is_some())
}

async fn validate_record(user: &UserRh, kind: &str, form: &RecordInput) -> laravel::Result<(String, bool)> {
    let (division, all) = access(user).await?;
    validate_kind(kind, form)?;
    if let Some(person) = form.person {
        let exists = db::query!("SELECT id FROM user_rh WHERE id={person} AND is_active=1 AND lower(coalesce(unit_code,'roxwood'))=lower(coalesce((SELECT unit_code FROM user_rh WHERE id={user.id}::bigint),'roxwood'))")
            .select_one()
            .await?;
        if exists.is_none() {
            invalid!(person => "PIC tidak ditemukan.");
        }
    }
    Ok((division, all))
}

async fn save_record_in(
    tx: &mut AnyTransaction<'_>,
    user: &UserRh,
    kind: &str,
    id: Option<i64>,
    form: &RecordInput,
    division: &str,
    all: bool,
) -> laravel::Result<i64> {
    let changed = {
        use crate::actions::letter_codes;
        letter_codes::lock(tx, kind).await?;
        let requested = letter_codes::normalize(form.code.as_deref().unwrap_or_default());
        let prefix = match kind {
            "files" => match form.category.as_deref() {
                Some("proposal") => "PRP",
                Some("cooperation") => "KER",
                Some("contract") => "KTR",
                Some("report") => "LPR",
                _ => "FIL",
            },
            "visits" => "AGD",
            "coordination" => "KOR",
            "confidential" if form.category.as_deref() == Some("outgoing") => "SKR",
            "confidential" => "SMR",
            _ => {
                laravel::abort!(404);
            }
        };
        let institution = if kind == "coordination" {
            form.scope.as_deref()
        } else {
            form.counterpart.as_deref()
        }
        .unwrap_or_default();
        let code = if requested.is_empty() {
            letter_codes::generate(tx, kind, prefix, form.date.as_deref(), institution, false).await?
        } else {
            requested
        };
        if code.len() > 100 {
            invalid!(code => "Nomor terlalu panjang.");
        }
        if !letter_codes::available(tx, kind, &code, id).await? {
            invalid!(code => "Nomor sudah digunakan.");
        }
        let changed = match kind {
            "files" => {
                if let Some(id) = id {
                    db::query!(tx, "UPDATE secretary_file_records SET file_code={code},title={form.title},file_category={form.category},reference_number={form.reference},counterparty_name={form.counterpart},document_date={form.date}::date,document_time={form.time}::time,status={form.status},description={form.notes},keywords={form.extra},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                } else {
                    db::query!(tx, "INSERT INTO secretary_file_records (owner_division,file_code,title,file_category,reference_number,counterparty_name,document_date,document_time,status,description,keywords,created_by,updated_by) VALUES ({division},{code},{form.title},{form.category},{form.reference},{form.counterpart},{form.date}::date,{form.time}::time,{form.status},{form.notes},{form.extra},{user.id}::bigint,{user.id}::bigint) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                }
            }
            "visits" => {
                if let Some(id) = id {
                    db::query!(tx, "UPDATE secretary_visit_agendas SET agenda_code={code},visitor_name={form.title},origin_name={form.counterpart},visit_date={form.date}::date,visit_time={form.time}::time,status={form.status},notes={form.notes},visit_purpose={form.extra},location={form.scope},pic_user_id={form.person},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                } else {
                    db::query!(tx, "INSERT INTO secretary_visit_agendas (owner_division,agenda_code,visitor_name,origin_name,visit_date,visit_time,status,notes,visit_purpose,location,pic_user_id,created_by,updated_by) VALUES ({division},{code},{form.title},{form.counterpart},{form.date}::date,{form.time}::time,{form.status},{form.notes},{form.extra},{form.scope},{form.person},{user.id}::bigint,{user.id}::bigint) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                }
            }
            "coordination" => {
                if let Some(id) = id {
                    db::query!(tx, "UPDATE secretary_internal_coordinations SET coordination_code={code},title={form.title},coordination_date={form.date}::date,start_time={form.time}::time,status={form.status},summary_notes={form.notes},follow_up_notes={form.extra},division_scope={form.scope},host_user_id={form.person},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                } else {
                    db::query!(tx, "INSERT INTO secretary_internal_coordinations (owner_division,coordination_code,title,coordination_date,start_time,status,summary_notes,follow_up_notes,division_scope,host_user_id,created_by,updated_by) VALUES ({division},{code},{form.title},{form.date}::date,{form.time}::time,{form.status},{form.notes},{form.extra},{form.scope},{form.person},{user.id}::bigint,{user.id}::bigint) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                }
            }
            "confidential" => {
                if let Some(id) = id {
                    db::query!(tx, "UPDATE secretary_confidential_letters SET register_code={code},subject={form.title},letter_direction={form.category},reference_number={form.reference},counterparty_name={form.counterpart},letter_date={form.date}::date,status={form.status},notes={form.notes},confidentiality_level={form.scope},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                } else {
                    db::query!(tx, "INSERT INTO secretary_confidential_letters (owner_division,register_code,subject,letter_direction,reference_number,counterparty_name,letter_date,status,notes,confidentiality_level,created_by,updated_by) VALUES ({division},{code},{form.title},{form.category},{form.reference},{form.counterpart},{form.date}::date,{form.status},{form.notes},{form.scope},{user.id}::bigint,{user.id}::bigint) RETURNING id").select_one().await?.map(|r| r.try_get::<i64>("id")).transpose()?
                }
            }
            _ => {
                laravel::abort!(404);
            }
        };
        changed
    };
    let Some(id) = changed else {
        laravel::abort!(404);
    };
    Ok(id)
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Redirect> {
    destroy_for(&user, &kind, id).await
}

async fn destroy_for(user: &UserRh, kind: &str, id: i64) -> laravel::Result<Redirect> {
    let (division, all) = access(user).await?;
    if kind == "files" {
        if linked_cooperation_record(id, &division, all).await? {
            laravel::abort!(409, "Kelola arsip ini melalui Input Kerja Sama.");
        }
    }
    let files = attachments(kind, &division, all).await?;
    let mut paths = Vec::new();
    for file in files.into_iter().filter(|f| f.record_id == id && f.available) {
        paths.push(attachment_path(kind, file.id, &division, all).await?);
    }
    let changed=match kind {
        "files" => db::query!("DELETE FROM secretary_file_records WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        "visits" => db::query!("DELETE FROM secretary_visit_agendas WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        "coordination" => db::query!("DELETE FROM secretary_internal_coordinations WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        "confidential" => db::query!("DELETE FROM secretary_confidential_letters WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        _ => {laravel::abort!(404);}
    };
    if !changed {
        laravel::abort!(404);
    }
    let disk = storage::disk("local")?;
    for path in paths {
        let _ = disk.delete(&path).await;
    }
    Ok(Redirect::to(format!("/dashboard/secretary/{kind}")).with("status", "Data sekretariat dihapus."))
}

#[derive(Serialize)]
struct Attachment {
    id: i64,
    record_id: i64,
    name: String,
    available: bool,
}

async fn attachments(kind: &str, division: &str, all: bool) -> laravel::Result<Vec<Attachment>> {
    let rows=match kind {
        "files" => db::query!("SELECT a.id,a.record_id AS record_id,a.file_name,coalesce(((r.file_category='cooperation' AND starts_with(a.file_path,'storage/general_affair/cooperation_inputs/')) OR (a.file_path LIKE 'secretary-attachments/%' OR starts_with(a.file_path, 'storage/secretary/')) OR
          (a.file_name='KTA' AND (a.file_path ~ '^cooperation-kta/[a-zA-Z0-9_-]+[.](jpg|png|webp|pdf)$' OR starts_with(a.file_path,'storage/general_affair/cooperation_inputs/')) AND r.file_category='cooperation'
            AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))
            AND EXISTS(SELECT 1 FROM general_affair_cooperation_inputs i WHERE i.code=r.file_code AND i.kta_path=a.file_path))),false) AS available
          FROM secretary_file_record_attachments a JOIN secretary_file_records r ON r.id=a.record_id
          WHERE {all} OR lower(r.owner_division)=lower({division}) ORDER BY a.id").select().await?,
        "visits" => db::query!("SELECT a.id,a.agenda_id AS record_id,a.file_name,((a.file_path LIKE 'secretary-attachments/%' OR starts_with(a.file_path, 'storage/secretary/'))) AS available FROM secretary_visit_agenda_attachments a JOIN secretary_visit_agendas r ON r.id=a.agenda_id WHERE {all} OR lower(r.owner_division)=lower({division}) ORDER BY a.id").select().await?,
        "coordination" => db::query!("SELECT a.id,a.coordination_id AS record_id,a.file_name,((a.file_path LIKE 'secretary-attachments/%' OR starts_with(a.file_path, 'storage/secretary/'))) AS available FROM secretary_internal_coordination_attachments a JOIN secretary_internal_coordinations r ON r.id=a.coordination_id WHERE {all} OR lower(r.owner_division)=lower({division}) ORDER BY a.id").select().await?,
        "confidential" => db::query!("SELECT a.id,a.letter_id AS record_id,a.file_name,((a.file_path LIKE 'secretary-attachments/%' OR starts_with(a.file_path, 'storage/secretary/'))) AS available FROM secretary_confidential_letter_attachments a JOIN secretary_confidential_letters r ON r.id=a.letter_id WHERE {all} OR lower(r.owner_division)=lower({division}) ORDER BY a.id").select().await?,
        _ => {laravel::abort!(404);}
    };
    rows.into_iter()
        .map(|r| -> laravel::Result<Attachment> {
            Ok(Attachment {
                id: r.try_get("id")?,
                record_id: r.try_get("record_id")?,
                name: r.try_get("file_name")?,
                available: r.try_get("available")?,
            })
        })
        .collect()
}

#[laravel::input]
#[validate(authenticated)]
pub struct AttachmentInput {
    #[validate(required, max_kilobytes(10240))]
    file: UploadedFile,
    #[validate(max_length(100000))]
    content: Option<String>,
}

async fn record_exists(kind: &str, id: i64, division: &str, all: bool) -> laravel::Result<bool> {
    Ok(match kind {
        "files" => db::query!("SELECT id FROM secretary_file_records WHERE id={id} AND ({all} OR lower(owner_division)=lower({division}))").select_one().await?.is_some(),
        "visits" => db::query!("SELECT id FROM secretary_visit_agendas WHERE id={id} AND ({all} OR lower(owner_division)=lower({division}))").select_one().await?.is_some(),
        "coordination" => db::query!("SELECT id FROM secretary_internal_coordinations WHERE id={id} AND ({all} OR lower(owner_division)=lower({division}))").select_one().await?.is_some(),
        "confidential" => db::query!("SELECT id FROM secretary_confidential_letters WHERE id={id} AND ({all} OR lower(owner_division)=lower({division}))").select_one().await?.is_some(),
        _ => false,
    })
}

pub async fn attach(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
    Valid(form): Valid<AttachmentInput>,
) -> laravel::Result<Redirect> {
    let (division, all) = access(&user).await?;
    if !record_exists(&kind, id, &division, all).await? {
        laravel::abort!(404);
    }
    store_attachment(&kind, id, form.file, form.content).await?;
    Ok(Redirect::to(format!("/dashboard/secretary/{kind}")).with("status", "Lampiran disimpan."))
}

struct PreparedAttachment {
    path: String,
    name: String,
    content: Option<String>,
    status: &'static str,
}

async fn store_attachment(
    kind: &str,
    id: i64,
    file: UploadedFile,
    content_input: Option<String>,
) -> laravel::Result<()> {
    let attachment = prepare_attachment(file, content_input).await?;
    let result = db::transaction(async |tx| insert_attachment(tx, kind, id, &attachment).await).await;
    if result.is_err() {
        let _ = storage::disk("local")?.delete(&attachment.path).await;
    }
    result
}

async fn prepare_attachment(file: UploadedFile, content_input: Option<String>) -> laravel::Result<PreparedAttachment> {
    let name = file
        .client_name()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let bytes = match file.bytes().await {
        Ok(bytes) => bytes,
        Err(_) => {
            laravel::abort!(422);
        }
    };
    let valid = match ext.as_str() {
        "pdf" => bytes.starts_with(b"%PDF-"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "doc" => bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]),
        "docx" | "xlsx" => bytes.starts_with(b"PK\x03\x04"),
        "txt" => !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok(),
        _ => false,
    };
    if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp")
        && content_input.as_deref().is_none_or(|v| v.trim().is_empty())
    {
        invalid!(content => "Isi dokumen wajib diketik untuk lampiran foto.");
    }
    if !valid || name.len() > 255 || bytes.len() > 10_000_000 {
        invalid!(file => "Format lampiran tidak didukung.");
    }
    let token = db::query!("SELECT replace(gen_random_uuid()::text,'-','') AS token")
        .select_one()
        .await?
        .unwrap()
        .try_get::<String>("token")?;
    let path = format!("secretary-attachments/{token}.{ext}");
    let disk = storage::disk("local")?;
    disk.put(&path, bytes.as_slice()).await?;
    let extracted = if content_input.as_deref().is_none_or(|s| s.trim().is_empty()) {
        let extension = ext.clone();
        let document = bytes.clone();
        tokio::task::spawn_blocking(move || super::document_management::extraction::extract(&extension, &document))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let manual = content_input.as_deref().filter(|s| !s.trim().is_empty());
    let content = manual.or(extracted.as_deref());
    let status = if extracted.is_some() {
        "done"
    } else if manual.is_some() {
        "manual"
    } else {
        "unsupported"
    };
    Ok(PreparedAttachment {
        path,
        name,
        content: content.map(str::to_owned),
        status,
    })
}

async fn insert_attachment(
    tx: &mut AnyTransaction<'_>,
    kind: &str,
    id: i64,
    attachment: &PreparedAttachment,
) -> laravel::Result<()> {
    let path = &attachment.path;
    let name = &attachment.name;
    let content = &attachment.content;
    let status = attachment.status;
    match kind {
        "files" => db::query!(tx, "INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM secretary_file_record_attachments WHERE record_id={id}").statement().await?,
        "visits" => db::query!(tx, "INSERT INTO secretary_visit_agenda_attachments (agenda_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM secretary_visit_agenda_attachments WHERE agenda_id={id}").statement().await?,
        "coordination" => db::query!(tx, "INSERT INTO secretary_internal_coordination_attachments (coordination_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM secretary_internal_coordination_attachments WHERE coordination_id={id}").statement().await?,
        "confidential" => db::query!(tx, "INSERT INTO secretary_confidential_letter_attachments (letter_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM secretary_confidential_letter_attachments WHERE letter_id={id}").statement().await?,
        _ => { laravel::abort!(404); }
    };
    Ok(())
}

async fn attachment_path(kind: &str, id: i64, division: &str, all: bool) -> laravel::Result<String> {
    let row=match kind {
        "files" => db::query!("SELECT a.file_path,coalesce((r.file_category='cooperation' AND starts_with(a.file_path,'storage/general_affair/cooperation_inputs/')) OR (a.file_name='KTA' AND r.file_category='cooperation'
          AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))
          AND EXISTS(SELECT 1 FROM general_affair_cooperation_inputs i WHERE i.code=r.file_code AND i.kta_path=a.file_path)),false) AS linked_kta
          FROM secretary_file_record_attachments a JOIN secretary_file_records r ON r.id=a.record_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        "visits" => db::query!("SELECT a.file_path,false AS linked_kta FROM secretary_visit_agenda_attachments a JOIN secretary_visit_agendas r ON r.id=a.agenda_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        "coordination" => db::query!("SELECT a.file_path,false AS linked_kta FROM secretary_internal_coordination_attachments a JOIN secretary_internal_coordinations r ON r.id=a.coordination_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        "confidential" => db::query!("SELECT a.file_path,false AS linked_kta FROM secretary_confidential_letter_attachments a JOIN secretary_confidential_letters r ON r.id=a.letter_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        _ => {laravel::abort!(404);}
    };
    let Some(row) = row else {
        laravel::abort!(404);
    };
    let path: String = row.try_get("file_path")?;
    let linked_kta: bool = row.try_get("linked_kta")?;
    let valid_kta = linked_kta
        && path
            .strip_prefix("cooperation-kta/")
            .or_else(|| path.strip_prefix("storage/general_affair/cooperation_inputs/"))
            .is_some_and(|name| {
                name.rsplit_once('.').is_some_and(|(stem, ext)| {
                    !stem.is_empty()
                        && stem
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                        && matches!(ext, "jpg" | "png" | "webp" | "pdf")
                })
            });
    if !((path.starts_with("secretary-attachments/") || path.starts_with("storage/secretary/")) || valid_kta)
        || path.split('/').any(|p| p == ".." || p == "." || p.is_empty())
        || path.contains('\\')
    {
        laravel::abort!(404);
    }
    Ok(path)
}

pub async fn download(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<FileResponse> {
    let (division, all) = access(&user).await?;
    let path = attachment_path(&kind, id, &division, all).await?;
    storage::response(&path)
}

#[derive(Serialize)]
pub struct AttachmentPreview {
    pub(super) success: bool,
    #[serde(rename = "type")]
    pub(super) kind: String,
    pub(super) title: String,
    pub(super) src: String,
    pub(super) content: Option<String>,
}

pub(super) fn preview_type(path: &str, documents: bool) -> laravel::Result<&'static str> {
    let Some(kind) = preview_kind(path, documents) else {
        laravel::abort!(415);
    };
    Ok(kind)
}

pub(super) fn preview_kind(path: &str, documents: bool) -> Option<&'static str> {
    let extension = std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    Some(match extension.as_str() {
        "jpg" | "jpeg" | "png" | "webp" => "image",
        "pdf" => "pdf",
        "doc" | "docx" | "xlsx" | "txt" if documents => "doc",
        _ => return None,
    })
}

pub(super) async fn preview_content(path: &str, stored: Option<String>) -> Option<String> {
    if stored.as_deref().is_some_and(|text| !text.trim().is_empty()) {
        return stored;
    }
    let extension = std::path::Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    let bytes = storage::get_with_limit(path, 16 * 1024 * 1024).await.ok()?;
    tokio::task::spawn_blocking(move || {
        if extension == "doc" {
            let text: String = String::from_utf8_lossy(&bytes)
                .chars()
                .map(|c| {
                    if c.is_control() && !matches!(c, '\n' | '\r' | '\t') {
                        ' '
                    } else {
                        c
                    }
                })
                .take(100_000)
                .collect();
            let text = text.trim().to_owned();
            (!text.is_empty()).then_some(text)
        } else {
            super::document_management::extraction::extract(&extension, &bytes)
        }
    })
    .await
    .ok()
    .flatten()
}

pub async fn preview(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Json<AttachmentPreview>> {
    let (division, all) = access(&user).await?;
    let path = attachment_path(&kind, id, &division, all).await?;
    let row = match kind.as_str() {
        "files" => {
            db::query!("SELECT file_name,extracted_text FROM secretary_file_record_attachments WHERE id={id}")
                .select_one()
                .await?
        }
        "visits" => {
            db::query!("SELECT file_name,extracted_text FROM secretary_visit_agenda_attachments WHERE id={id}")
                .select_one()
                .await?
        }
        "coordination" => {
            db::query!("SELECT file_name,extracted_text FROM secretary_internal_coordination_attachments WHERE id={id}")
                .select_one()
                .await?
        }
        "confidential" => {
            db::query!("SELECT file_name,extracted_text FROM secretary_confidential_letter_attachments WHERE id={id}")
                .select_one()
                .await?
        }
        _ => {
            laravel::abort!(404);
        }
    }
    .or_abort(404)?;
    if !storage::exists(&path).await? {
        laravel::abort!(404);
    }
    let title = row
        .try_get::<Option<String>>("file_name")?
        .unwrap_or_else(|| path.clone());
    let preview_kind = preview_type(&path, true)?;
    let content = if preview_kind == "doc" {
        preview_content(&path, row.try_get("extracted_text")?).await
    } else {
        None
    };
    Ok(Json(AttachmentPreview {
        success: true,
        kind: preview_kind.to_owned(),
        title,
        src: format!("/dashboard/secretary/{kind}/attachments/{id}"),
        content,
    }))
}

pub async fn remove_attachment(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Redirect> {
    let (division, all) = access(&user).await?;
    let path = attachment_path(&kind, id, &division, all).await?;
    if path.starts_with("cooperation-kta/") || path.starts_with("storage/general_affair/cooperation_inputs/") {
        laravel::abort!(409, "Kelola lampiran KTA melalui Input Kerja Sama.");
    }
    let deleted = match kind.as_str() {
        "files" => db::query!("DELETE FROM secretary_file_record_attachments WHERE id={id} RETURNING id")
            .select_one()
            .await?
            .is_some(),
        "visits" => db::query!("DELETE FROM secretary_visit_agenda_attachments WHERE id={id} RETURNING id")
            .select_one()
            .await?
            .is_some(),
        "coordination" => {
            db::query!("DELETE FROM secretary_internal_coordination_attachments WHERE id={id} RETURNING id")
                .select_one()
                .await?
                .is_some()
        }
        "confidential" => {
            db::query!("DELETE FROM secretary_confidential_letter_attachments WHERE id={id} RETURNING id")
                .select_one()
                .await?
                .is_some()
        }
        _ => {
            laravel::abort!(404);
        }
    };
    if deleted {
        let _ = storage::disk("local")?.delete(&path).await;
    }
    Ok(Redirect::to(format!("/dashboard/secretary/{kind}")).with("status", "Lampiran dihapus."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacySecretaryAction {
    #[validate(required, max_length(80))]
    action: String,
    agenda_id: Option<i64>,
    coordination_id: Option<i64>,
    letter_id: Option<i64>,
    record_id: Option<i64>,
    #[validate(max_length(10000))]
    agenda_code: Option<String>,
    #[validate(max_length(10000))]
    visitor_name: Option<String>,
    #[validate(max_length(10000))]
    origin_name: Option<String>,
    #[validate(max_length(10000))]
    visit_purpose: Option<String>,
    #[validate(max_length(10000))]
    visit_date: Option<String>,
    #[validate(max_length(10000))]
    visit_time: Option<String>,
    #[validate(max_length(10000))]
    location: Option<String>,
    pic_user_id: Option<i32>,
    #[validate(max_length(10000))]
    notes: Option<String>,
    #[validate(max_length(10000))]
    coordination_code: Option<String>,
    #[validate(max_length(10000))]
    title: Option<String>,
    #[validate(max_length(10000))]
    division_scope: Option<String>,
    host_user_id: Option<i32>,
    #[validate(max_length(10000))]
    coordination_date: Option<String>,
    #[validate(max_length(10000))]
    start_time: Option<String>,
    #[validate(max_length(10000))]
    summary_notes: Option<String>,
    #[validate(max_length(10000))]
    follow_up_notes: Option<String>,
    #[validate(max_length(10000))]
    register_code: Option<String>,
    #[validate(max_length(10000))]
    reference_number: Option<String>,
    #[validate(max_length(10000))]
    letter_direction: Option<String>,
    #[validate(max_length(10000))]
    subject: Option<String>,
    #[validate(max_length(10000))]
    counterparty_name: Option<String>,
    #[validate(max_length(10000))]
    confidentiality_level: Option<String>,
    #[validate(max_length(10000))]
    letter_date: Option<String>,
    #[validate(max_length(10000))]
    file_category: Option<String>,
    #[validate(max_length(10000))]
    document_date: Option<String>,
    #[validate(max_length(10000))]
    keywords: Option<String>,
    #[validate(max_length(10000))]
    description: Option<String>,
    #[validate(max_length(10000))]
    attachment_content: Option<String>,
    #[serde(default)]
    #[validate(max_items(10), max_kilobytes(10240))]
    attachments: Vec<UploadedFile>,
    #[validate(max_length(40))]
    status: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacySecretaryAction>,
) -> laravel::Result<Redirect> {
    if matches!(
        form.action.as_str(),
        "save_visit_agenda"
            | "edit_visit_agenda"
            | "save_internal_coordination"
            | "edit_internal_coordination"
            | "save_confidential_letter"
            | "edit_confidential_letter"
            | "save_file_record"
            | "edit_file_record"
    ) {
        return legacy_save(&user, form).await;
    }
    let (kind, id, update) = match form.action.as_str() {
        "update_visit_status" => ("visits", form.agenda_id, true),
        "delete_visit_agenda" => ("visits", form.agenda_id, false),
        "update_coordination_status" => ("coordination", form.coordination_id, true),
        "delete_internal_coordination" => ("coordination", form.coordination_id, false),
        "update_confidential_status" => ("confidential", form.letter_id, true),
        "delete_confidential_letter" => ("confidential", form.letter_id, false),
        "update_file_record_status" => ("files", form.record_id, true),
        "delete_file_record" => ("files", form.record_id, false),
        _ => {
            invalid!(action => "Aksi sekretariat tidak dikenal.");
        }
    };
    let Some(id) = id.filter(|id| *id > 0) else {
        invalid!(action => "ID data tidak valid.");
    };
    if !update {
        return destroy_for(&user, kind, id).await;
    }
    let (division, all) = access(&user).await?;
    let status = form.status.as_deref().unwrap_or(match kind {
        "visits" => "scheduled",
        "coordination" | "files" => "draft",
        _ => "logged",
    });
    let valid = match kind {
        "visits" => matches!(status, "scheduled" | "ongoing" | "completed" | "cancelled"),
        "coordination" => matches!(status, "draft" | "scheduled" | "done" | "cancelled"),
        "confidential" => matches!(status, "logged" | "sealed" | "distributed" | "archived"),
        "files" => matches!(status, "draft" | "review" | "active" | "archived"),
        _ => false,
    };
    if !valid {
        invalid!(status => "Status tidak valid.");
    }
    if kind == "files" && linked_cooperation_record(id, &division, all).await? {
        laravel::abort!(409, "Kelola arsip ini melalui Input Kerja Sama.");
    }
    let changed = match kind {
        "visits" => db::query!("UPDATE secretary_visit_agendas SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        "coordination" => db::query!("UPDATE secretary_internal_coordinations SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        "confidential" => db::query!("UPDATE secretary_confidential_letters SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        "files" => db::query!("UPDATE secretary_file_records SET status={status},updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND ({all} OR lower(owner_division)=lower({division})) RETURNING id").select_one().await?.is_some(),
        _ => false,
    };
    if !changed {
        laravel::abort!(404);
    }
    Ok(Redirect::to(format!("/dashboard/secretary/{kind}")).with("status", "Status sekretariat diperbarui."))
}

async fn legacy_save(user: &UserRh, form: LegacySecretaryAction) -> laravel::Result<Redirect> {
    let editing = form.action.starts_with("edit_");
    let (kind, id, input) = match form.action.as_str() {
        "save_visit_agenda" | "edit_visit_agenda" => (
            "visits",
            form.agenda_id,
            RecordInput {
                attachments: form.attachments,
                attachment_content: form.attachment_content,
                code: form.agenda_code,
                title: form.visitor_name.unwrap_or_default(),
                counterpart: form.origin_name,
                extra: form.visit_purpose,
                date: form.visit_date,
                time: form.visit_time,
                scope: form.location,
                person: form.pic_user_id,
                status: form.status.unwrap_or_else(|| "scheduled".into()),
                notes: form.notes,
                category: None,
                reference: None,
            },
        ),
        "save_internal_coordination" | "edit_internal_coordination" => (
            "coordination",
            form.coordination_id,
            RecordInput {
                attachments: form.attachments,
                attachment_content: form.attachment_content,
                code: form.coordination_code,
                title: form.title.unwrap_or_default(),
                scope: form.division_scope,
                person: form.host_user_id,
                date: form.coordination_date,
                time: form.start_time,
                notes: form.summary_notes,
                extra: form.follow_up_notes,
                status: form.status.unwrap_or_else(|| "draft".into()),
                category: None,
                reference: None,
                counterpart: None,
            },
        ),
        "save_confidential_letter" | "edit_confidential_letter" => (
            "confidential",
            form.letter_id,
            RecordInput {
                attachments: form.attachments,
                attachment_content: form.attachment_content,
                code: form.register_code,
                title: form.subject.unwrap_or_default(),
                reference: form.reference_number,
                category: Some(form.letter_direction.unwrap_or_else(|| "incoming".into())),
                counterpart: form.counterparty_name,
                scope: Some(form.confidentiality_level.unwrap_or_else(|| "confidential".into())),
                date: form.letter_date,
                status: form.status.unwrap_or_else(|| "logged".into()),
                notes: form.notes,
                time: None,
                person: None,
                extra: None,
            },
        ),
        "save_file_record" | "edit_file_record" => (
            "files",
            form.record_id,
            RecordInput {
                attachments: form.attachments,
                attachment_content: form.attachment_content,
                code: form.reference_number.clone(),
                reference: form.reference_number,
                title: form.title.unwrap_or_default(),
                counterpart: form.counterparty_name,
                category: Some(form.file_category.unwrap_or_else(|| "other".into())),
                date: form.document_date,
                status: form.status.unwrap_or_else(|| "draft".into()),
                notes: form.description,
                extra: form.keywords,
                time: None,
                person: None,
                scope: None,
            },
        ),
        _ => {
            invalid!(action => "Aksi sekretariat tidak dikenal.");
        }
    };
    access(user).await?;
    if editing && id.is_none_or(|id| id <= 0) {
        invalid!(action => "ID data tidak valid.");
    }
    if input.title.trim().is_empty() || input.title.len() > 200 {
        invalid!(title => "Nama atau judul wajib diisi dan maksimal 200 karakter.");
    }
    if input
        .date
        .as_deref()
        .is_none_or(|date| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err())
    {
        invalid!(date => "Tanggal tidak valid.");
    }
    if input
        .time
        .as_deref()
        .is_some_and(|time| chrono::NaiveTime::parse_from_str(time, "%H:%M").is_err())
    {
        invalid!(time => "Waktu tidak valid.");
    }
    if kind == "files" && input.reference.as_deref().is_none_or(|s| s.trim().is_empty()) {
        invalid!(reference_number => "Nomor referensi wajib diisi.");
    }
    if input.reference.as_deref().is_some_and(|s| s.len() > 150)
        || input.counterpart.as_deref().is_some_and(|s| s.len() > 150)
        || input.scope.as_deref().is_some_and(|s| s.len() > 100)
    {
        invalid!(title => "Data sekretariat melebihi panjang yang diizinkan.");
    }
    save(user, kind, if editing { id } else { None }, input).await
}
