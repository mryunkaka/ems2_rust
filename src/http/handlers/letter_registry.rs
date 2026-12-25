use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::UserRh;

pub(super) async fn access(user: &UserRh) -> laravel::Result<(String, bool)> {
    super::secretary_records::access(user).await
}

pub(super) fn can_access(_user: &UserRh, division: &str, _unit: &str) -> bool {
    matches!(
        crate::http::middleware::normalize_division(division).as_str(),
        "medis"
            | "executive"
            | "secretary"
            | "human capital"
            | "disciplinary committee"
            | "human resource"
            | "general affair"
            | "medical affair"
            | "forensic"
    )
}

fn is_receiver(user: &UserRh) -> bool {
    let role = user.role.trim().to_lowercase();
    !role.is_empty() && role != "staff"
}

#[derive(Serialize)]
struct Entry {
    kind: String,
    data: Value,
}
#[derive(Serialize)]
struct Attachment {
    id: i64,
    kind: String,
    parent: i64,
    name: Option<String>,
    available: bool,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    render(&user, false).await
}
async fn render(user: &UserRh, monitor: bool) -> laravel::Result<Page> {
    let (division, all) = access(user).await?;
    let management = division != "Medis";
    let rows=db::query!("SELECT 'incoming' AS kind,(to_jsonb(t)-'created_ip')::text AS data FROM incoming_letters t WHERE {all} OR lower(t.division_scope)=lower({division}) OR ({monitor} AND (t.division_scope='All Divisi' OR ({management} AND t.division_scope='All Divisi Manajemen'))) UNION ALL SELECT 'outgoing',to_jsonb(t)::text FROM outgoing_letters t WHERE {all} OR lower(t.division_scope)=lower({division}) OR ({monitor} AND (t.division_scope='All Divisi' OR ({management} AND t.division_scope='All Divisi Manajemen'))) UNION ALL SELECT 'minutes',to_jsonb(t)::text FROM meeting_minutes t WHERE {all} OR lower(t.division_scope)=lower({division}) OR ({monitor} AND (t.division_scope='All Divisi' OR ({management} AND t.division_scope='All Divisi Manajemen')))")
        .select().await?;
    let entries = rows
        .into_iter()
        .map(|r| -> laravel::Result<Entry> {
            let raw: String = r.try_get("data")?;
            Ok(Entry {
                kind: r.try_get("kind")?,
                data: serde_json::from_str(&raw).unwrap_or(Value::Null),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let rows=db::query!("SELECT 'incoming' AS kind,a.id,a.incoming_letter_id AS parent,a.file_name,(a.file_path LIKE 'letter-registry/%' OR starts_with(a.file_path, 'storage/letters/')) AS available FROM incoming_letter_attachments a JOIN incoming_letters t ON t.id=a.incoming_letter_id WHERE {all} OR lower(t.division_scope)=lower({division}) OR ({monitor} AND (t.division_scope='All Divisi' OR ({management} AND t.division_scope='All Divisi Manajemen'))) UNION ALL SELECT 'outgoing',a.id,a.outgoing_letter_id,a.file_name,(a.file_path LIKE 'letter-registry/%' OR starts_with(a.file_path, 'storage/letters/')) FROM outgoing_letter_attachments a JOIN outgoing_letters t ON t.id=a.outgoing_letter_id WHERE {all} OR lower(t.division_scope)=lower({division}) OR ({monitor} AND (t.division_scope='All Divisi' OR ({management} AND t.division_scope='All Divisi Manajemen'))) UNION ALL SELECT 'minutes',a.id,a.meeting_minutes_id,a.file_name,(a.file_path LIKE 'letter-registry/%' OR starts_with(a.file_path, 'storage/letters/')) FROM meeting_minutes_attachments a JOIN meeting_minutes t ON t.id=a.meeting_minutes_id WHERE {all} OR lower(t.division_scope)=lower({division}) OR ({monitor} AND (t.division_scope='All Divisi' OR ({management} AND t.division_scope='All Divisi Manajemen')))")
        .select().await?;
    let attachments = rows
        .into_iter()
        .map(|r| -> laravel::Result<Attachment> {
            Ok(Attachment {
                id: r.try_get("id")?,
                kind: r.try_get("kind")?,
                parent: r.try_get("parent")?,
                name: r.try_get("file_name")?,
                available: r.try_get("available")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let hospital = crate::http::unit_scope::hospital();
    let people=db::query!("SELECT id,full_name FROM user_rh WHERE is_active=1 AND is_verified=1 AND lower(COALESCE(unit_code,'roxwood'))={hospital} ORDER BY full_name")
        .select().await?.into_iter().map(|r| -> laravel::Result<Value> {
            Ok(json!({"id":r.try_get::<i32>("id")?,"name":r.try_get::<String>("full_name")?}))
        }).collect::<laravel::Result<Vec<_>>>()?;
    let can_restore = matches!(user.role.as_str(), "Director" | "Vice Director");
    Ok(inertia::render(
        "LetterRegistry",
        props! {entries,attachments,people,monitor,can_restore,division},
    ))
}
pub async fn monitoring(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    render(&user, true).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct LetterInput {
    #[serde(default)]
    #[validate(max_items(10), max_kilobytes(4883))]
    attachments: Vec<UploadedFile>,
    #[validate(max_length(100000))]
    attachment_content: Option<String>,
    #[validate(required, one_of("incoming", "outgoing", "minutes"))]
    kind: String,
    #[validate(max_length(32))]
    code: Option<String>,
    #[validate(max_length(160))]
    institution: Option<String>,
    #[validate(max_length(160))]
    contact: Option<String>,
    #[validate(max_length(64))]
    phone: Option<String>,
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(100000))]
    body: Option<String>,
    #[validate(max_length(100000))]
    decisions: Option<String>,
    #[validate(max_length(100000))]
    follow_up: Option<String>,
    #[validate(max_length(100000))]
    participants: Option<String>,
    #[validate(date)]
    date: Option<String>,
    time: Option<String>,
    #[validate(required, max_length(64))]
    scope: String,
    target: Option<i32>,
    incoming: Option<i64>,
    outgoing: Option<i64>,
}
pub(super) async fn editable(kind: &str, id: i64, _user: &UserRh, division: &str, all: bool) -> laravel::Result<bool> {
    Ok(all || owned(kind, id, division).await?)
}

async fn readable(kind: &str, id: i64, division: &str, all: bool) -> laravel::Result<bool> {
    if all || owned(kind, id, division).await? || owned(kind, id, "All Divisi").await? {
        return Ok(true);
    }
    Ok(division != "Medis" && owned(kind, id, "All Divisi Manajemen").await?)
}

pub(super) async fn owned(kind: &str, id: i64, division: &str) -> laravel::Result<bool> {
    let row = match kind {
        "incoming" => {
            db::query!("SELECT id FROM incoming_letters WHERE id={id} AND lower(division_scope)=lower({division})")
                .select_one()
                .await?
        }
        "outgoing" => {
            db::query!("SELECT id FROM outgoing_letters WHERE id={id} AND lower(division_scope)=lower({division})")
                .select_one()
                .await?
        }
        "minutes" => {
            db::query!("SELECT id FROM meeting_minutes WHERE id={id} AND lower(division_scope)=lower({division})")
                .select_one()
                .await?
        }
        _ => {
            laravel::abort!(404);
        }
    };
    Ok(row.is_some())
}

pub(super) async fn minutes_institution(incoming: Option<i64>, outgoing: Option<i64>) -> laravel::Result<String> {
    let row = db::query!(
        "SELECT coalesce(nullif(btrim((SELECT institution_name FROM outgoing_letters WHERE id={outgoing})),''), nullif(btrim((SELECT institution_name FROM incoming_letters WHERE id={incoming})),''), 'SR') AS institution"
    )
    .select_one()
    .await?
    .expect("minutes institution");
    Ok(row.try_get("institution")?)
}
async fn save(user: &UserRh, id: Option<i64>, mut f: LetterInput) -> laravel::Result<Redirect> {
    let files = std::mem::take(&mut f.attachments);
    let content = f.attachment_content.take().filter(|s| !s.trim().is_empty());
    if f.title.trim().is_empty() {
        invalid!(title => "Judul wajib diisi.");
    }
    if content.is_none() && files.iter().any(is_photo) {
        invalid!(attachment_content => "Isi dokumen wajib diketik untuk lampiran foto.");
    }
    let institution = f.institution.as_deref().unwrap_or_default();
    let contact = f.contact.as_deref().unwrap_or_default();
    let phone = f.phone.as_deref().unwrap_or_default();
    let body = f.body.as_deref().unwrap_or_default();
    let decisions = f.decisions.as_deref().unwrap_or_default();
    let follow_up = f.follow_up.as_deref().unwrap_or_default();
    let participants = f.participants.as_deref().unwrap_or_default();
    let (division, _) = access(user).await?;
    if f.kind == "minutes"
        && f.title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .eq_ignore_ascii_case("notulen rapat internal/external 10-1 rumah sakit")
    {
        f.scope = division.clone();
    }
    if !f.scope.eq_ignore_ascii_case(&division) {
        invalid!(scope => "Divisi tujuan tidak diizinkan.");
    }
    if let Some(id) = id {
        if !owned(&f.kind, id, &division).await? {
            laravel::abort!(404);
        }
    }
    if f.kind != "outgoing" && (f.date.is_none() || f.time.as_deref().is_none_or(|t| !valid_time(t))) {
        invalid!(date => "Tanggal dan waktu yang valid wajib diisi.");
    }
    if f.time.as_deref().is_some_and(|t| !valid_time(t)) {
        invalid!(time => "Waktu harus HH:MM.");
    }
    if f.kind != "minutes" && institution.trim().is_empty() {
        invalid!(institution => "Instansi wajib diisi.");
    }
    if f.kind != "incoming" && body.trim().is_empty() {
        invalid!(body => "Isi wajib diisi.");
    }
    if f.kind == "minutes" && participants.trim().is_empty() {
        invalid!(participants => "Peserta wajib diisi.");
    }
    if let Some(link) = f.incoming {
        if !owned("incoming", link, &division).await? {
            invalid!(incoming => "Surat masuk tidak tersedia.");
        }
    }
    if let Some(link) = f.outgoing {
        if !owned("outgoing", link, &division).await? {
            invalid!(outgoing => "Surat keluar tidak tersedia.");
        }
    }
    let hospital = crate::http::unit_scope::hospital();
    let target = if f.kind == "incoming" {
        let Some(target) = f.target else {
            invalid!(target => "Tujuan wajib dipilih.");
        };
        let row=db::query!("SELECT full_name,role FROM user_rh WHERE id={target} AND is_active=1 AND is_verified=1 AND lower(COALESCE(unit_code,'roxwood'))={hospital}").select_one().await?;
        let Some(row) = row else {
            invalid!(target => "Tujuan tidak ditemukan.");
        };
        Some((
            target,
            row.try_get::<String>("full_name")?,
            row.try_get::<String>("role")?,
        ))
    } else {
        None
    };
    let mut code_institution = institution.to_owned();
    if f.kind == "minutes" {
        code_institution = minutes_institution(f.incoming, f.outgoing).await?;
    }
    let mut attachments = Vec::new();
    let result = async {
        for file in files {
            attachments.push(prepare_attachment(file, content.as_deref(), 5_000_000).await?);
        }
        db::transaction(async |tx| {
        use crate::actions::letter_codes;
        letter_codes::lock(tx, &f.kind).await?;
        let requested = letter_codes::normalize(f.code.as_deref().unwrap_or_default());
        let code = if requested.is_empty() {
            let prefix = match f.kind.as_str() { "incoming" => "SM", "outgoing" => "SK", _ => "NOT" };
            let date = if f.kind == "minutes" { f.date.as_deref() } else { None };
            letter_codes::generate(tx, &f.kind, prefix, date, &code_institution, false).await?
        } else { requested };
        if code.len() > 32 { invalid!(code => "Nomor surat terlalu panjang."); }
        if !letter_codes::available(tx, &f.kind, &code, id).await? {
            invalid!(code => "Nomor surat sudah digunakan.");
        }
        let changed=match (f.kind.as_str(),id) {
            ("incoming",None)=>{
                let (target,name,role)=target.unwrap();
                db::query!(tx, "INSERT INTO incoming_letters (letter_code,institution_name,sender_name,sender_phone,meeting_topic,appointment_date,appointment_time,division_scope,target_user_id,target_name_snapshot,target_role_snapshot,notes,submitted_at) VALUES ({code},{institution},{contact},{phone},{f.title},CAST({f.date} AS date),CAST({f.time} AS time),{f.scope},{target},{name},{role},{body},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') RETURNING id").select_one().await
            },
            ("incoming",Some(id))=>{
                let (target,name,role)=target.unwrap();
                db::query!(tx, "UPDATE incoming_letters SET letter_code={code},institution_name={institution},sender_name={contact},sender_phone={phone},meeting_topic={f.title},appointment_date=CAST({f.date} AS date),appointment_time=CAST({f.time} AS time),division_scope={f.scope},target_user_id={target},target_name_snapshot={name},target_role_snapshot={role},notes={body} WHERE id={id} RETURNING id").select_one().await
            },
            ("outgoing",None)=>db::query!(tx, "INSERT INTO outgoing_letters (outgoing_code,incoming_letter_id,institution_name,recipient_name,recipient_contact,subject,letter_body,appointment_date,appointment_time,division_scope,created_by,created_at) VALUES ({code},{f.incoming},{institution},{contact},{phone},{f.title},{body},CAST({f.date} AS date),CAST({f.time} AS time),{f.scope},{user.id}::bigint,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') RETURNING id").select_one().await,
            ("outgoing",Some(id))=>db::query!(tx, "UPDATE outgoing_letters SET outgoing_code={code},incoming_letter_id={f.incoming},institution_name={institution},recipient_name={contact},recipient_contact={phone},subject={f.title},letter_body={body},appointment_date=CAST({f.date} AS date),appointment_time=CAST({f.time} AS time),division_scope={f.scope},revision_count=revision_count+1,revision_label='revisi-' || CASE WHEN revision_count+1<10 THEN '0' ELSE '' END || (revision_count+1)::text,updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} RETURNING id").select_one().await,
            ("minutes",None)=>db::query!(tx, "INSERT INTO meeting_minutes (incoming_letter_id,outgoing_letter_id,minutes_code,meeting_title,meeting_date,meeting_time,division_scope,participants,summary,decisions,follow_up,created_by) VALUES ({f.incoming},{f.outgoing},{code},{f.title},CAST({f.date} AS date),CAST({f.time} AS time),{f.scope},{participants},{body},{decisions},{follow_up},{user.id}::bigint) RETURNING id").select_one().await,
            ("minutes",Some(id))=>db::query!(tx, "UPDATE meeting_minutes SET minutes_code={code},incoming_letter_id={f.incoming},outgoing_letter_id={f.outgoing},meeting_title={f.title},meeting_date=CAST({f.date} AS date),meeting_time=CAST({f.time} AS time),division_scope={f.scope},participants={participants},summary={body},decisions={decisions},follow_up={follow_up},revision_count=revision_count+1,revision_label='revisi-' || CASE WHEN revision_count+1<10 THEN '0' ELSE '' END || (revision_count+1)::text,updated_by={user.id}::bigint,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} RETURNING id").select_one().await,
            _=>{laravel::abort!(404);}
        };
        let Some(row) = changed? else { laravel::abort!(404); };
        let record_id = row.try_get::<i64>("id")?;
        for attachment in &attachments {
            insert_attachment(tx, &f.kind, record_id, attachment).await?;
        }
        Ok(())
    }).await
    }.await;
    if result.is_err() {
        let disk = storage::disk("local")?;
        for attachment in &attachments {
            let _ = disk.delete(&attachment.path).await;
        }
    }
    result?;
    Ok(Redirect::to("/dashboard/letter-registry").with("status", "Data surat disimpan."))
}
fn valid_time(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && b[0..2].iter().chain(b[3..5].iter()).all(u8::is_ascii_digit)
        && t[..2].parse::<u8>().is_ok_and(|h| h < 24)
        && t[3..].parse::<u8>().is_ok_and(|m| m < 60)
}
pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(f): Valid<LetterInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, f).await
}
pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(f): Valid<LetterInput>,
) -> laravel::Result<Redirect> {
    save(&user, Some(id), f).await
}
pub async fn read(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    read_for(&user, id).await
}

async fn read_for(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    let (division, all) = access(user).await?;
    if !owned("incoming", id, &division).await? || !editable("incoming", id, user, &division, all).await? {
        laravel::abort!(404);
    }
    db::query!("UPDATE incoming_letters SET status='read',read_by={user.id}::bigint,read_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id} AND status='unread'")
        .statement()
        .await?;
    Ok(Redirect::to("/dashboard/letter-registry").with("status", "Surat ditandai dibaca."))
}
pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Redirect> {
    destroy_for(&user, &kind, id).await
}

async fn destroy_for(user: &UserRh, kind: &str, id: i64) -> laravel::Result<Redirect> {
    let (division, _) = access(user).await?;
    if !is_receiver(user) {
        laravel::abort!(403);
    }
    if !owned(kind, id, &division).await? {
        laravel::abort!(404);
    }
    let paths = attachment_rows(kind, id).await?;
    db::transaction(async |tx| {
        match kind {
            "incoming" => {
                db::query!(tx, "UPDATE outgoing_letters SET incoming_letter_id=NULL WHERE incoming_letter_id={id} AND lower(division_scope)=lower({division})").statement().await?;
                db::query!(tx, "UPDATE meeting_minutes SET incoming_letter_id=NULL WHERE incoming_letter_id={id} AND lower(division_scope)=lower({division})").statement().await?;
                db::query!(tx, "DELETE FROM incoming_letters WHERE id={id}").statement().await?;
            }
            "outgoing" => {
                db::query!(tx, "UPDATE meeting_minutes SET outgoing_letter_id=NULL WHERE outgoing_letter_id={id} AND lower(division_scope)=lower({division})").statement().await?;
                db::query!(tx, "DELETE FROM outgoing_letters WHERE id={id}").statement().await?;
            }
            "minutes" => {
                db::query!(tx, "DELETE FROM meeting_minutes WHERE id={id}").statement().await?;
            }
            _ => { laravel::abort!(404); }
        }
        Ok(())
    }).await?;
    let disk = storage::disk("local")?;
    for (_, path) in paths {
        if safe_path(&path) {
            let _ = disk.delete(&path).await;
        }
    }
    Ok(Redirect::to("/dashboard/letter-registry").with("status", "Data surat dihapus."))
}
async fn attachment_rows(kind: &str, id: i64) -> laravel::Result<Vec<(i64, String)>> {
    let rows = match kind {
        "incoming" => {
            db::query!("SELECT id,file_path FROM incoming_letter_attachments WHERE incoming_letter_id={id}")
                .select()
                .await?
        }
        "outgoing" => {
            db::query!("SELECT id,file_path FROM outgoing_letter_attachments WHERE outgoing_letter_id={id}")
                .select()
                .await?
        }
        "minutes" => {
            db::query!("SELECT id,file_path FROM meeting_minutes_attachments WHERE meeting_minutes_id={id}")
                .select()
                .await?
        }
        _ => {
            laravel::abort!(404);
        }
    };
    rows.into_iter()
        .map(|r| Ok((r.try_get("id")?, r.try_get("file_path")?)))
        .collect()
}
fn safe_path(path: &str) -> bool {
    (path.starts_with("letter-registry/") || path.starts_with("storage/letters/"))
        && !path.contains('\\')
        && !path.split('/').any(|p| p.is_empty() || p == "." || p == "..")
}
#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    file: UploadedFile,
    #[validate(max_length(100000))]
    content: Option<String>,
}
fn is_photo(file: &UploadedFile) -> bool {
    let name = file.client_name().to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp"].iter().any(|ext| name.ends_with(ext))
}

pub async fn upload(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
    Valid(f): Valid<Upload>,
) -> laravel::Result<Redirect> {
    let (division, all) = access(&user).await?;
    if !editable(&kind, id, &user, &division, all).await? {
        laravel::abort!(404);
    }
    if is_photo(&f.file) && f.content.as_deref().is_none_or(|s| s.trim().is_empty()) {
        invalid!(content => "Isi dokumen wajib diketik untuk lampiran foto.");
    }
    let attachment = prepare_attachment(f.file, f.content.as_deref(), 5_000_000).await?;
    let result = db::transaction(async |tx| insert_attachment(tx, &kind, id, &attachment).await).await;
    if result.is_err() {
        let _ = storage::disk("local")?.delete(&attachment.path).await;
    }
    result?;
    Ok(Redirect::to("/dashboard/letter-registry").with("status", "Lampiran disimpan."))
}

struct PreparedAttachment {
    path: String,
    name: String,
    content: Option<String>,
    status: String,
}

async fn prepare_attachment(
    file: UploadedFile,
    content: Option<&str>,
    limit: usize,
) -> laravel::Result<PreparedAttachment> {
    let name = file
        .client_name()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let bytes = file.bytes().await.map_err(|_| laravel::Error::msg("Upload gagal"))?;
    let valid = match ext.as_str() {
        "pdf" => bytes.starts_with(b"%PDF-"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "doc" => bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]),
        "docx" | "xlsx" => bytes.starts_with(b"PK\x03\x04"),
        "txt" => !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok(),
        _ => false,
    };
    if !valid || name.len() > 255 || bytes.len() > limit {
        invalid!(file => "Format atau ukuran lampiran tidak valid.");
    }
    let token = db::query!("SELECT replace(gen_random_uuid()::text,'-','') AS token")
        .select_one()
        .await?
        .unwrap()
        .try_get::<String>("token")?;
    let path = format!("letter-registry/{token}.{ext}");
    let disk = storage::disk("local")?;
    disk.put(&path, bytes.as_slice()).await?;
    let extracted = if content.is_none_or(|s| s.trim().is_empty()) {
        let extension = ext.clone();
        tokio::task::spawn_blocking(move || super::document_management::extraction::extract(&extension, &bytes))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let manual = content.filter(|s| !s.trim().is_empty());
    let status = if manual.is_some() {
        "manual"
    } else if extracted.is_some() {
        "done"
    } else {
        "unsupported"
    };
    Ok(PreparedAttachment {
        path,
        name,
        content: manual.map(str::to_owned).or(extracted),
        status: status.into(),
    })
}

async fn insert_attachment(
    tx: &mut db::AnyTransaction<'_>,
    kind: &str,
    id: i64,
    attachment: &PreparedAttachment,
) -> laravel::Result<()> {
    let path = &attachment.path;
    let name = &attachment.name;
    let content = &attachment.content;
    let status = &attachment.status;
    match kind {
        "incoming" => db::query!(tx, "INSERT INTO incoming_letter_attachments (incoming_letter_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM incoming_letter_attachments WHERE incoming_letter_id={id}").statement().await?,
        "outgoing" => db::query!(tx, "INSERT INTO outgoing_letter_attachments (outgoing_letter_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM outgoing_letter_attachments WHERE outgoing_letter_id={id}").statement().await?,
        "minutes" => db::query!(tx, "INSERT INTO meeting_minutes_attachments (meeting_minutes_id,file_path,file_name,extracted_text,extraction_status,sort_order) SELECT {id},{path},{name},{content},{status},coalesce(max(sort_order),0)+1 FROM meeting_minutes_attachments WHERE meeting_minutes_id={id}").statement().await?,
        _ => { laravel::abort!(404); }
    };
    Ok(())
}

pub async fn download(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, parent, id)): Params<(String, i64, i64)>,
) -> laravel::Result<FileResponse> {
    let (division, all) = access(&user).await?;
    if !readable(&kind, parent, &division, all).await? {
        laravel::abort!(404);
    }
    let paths = attachment_rows(&kind, parent).await?;
    let Some((_, path)) = paths.into_iter().find(|(key, _)| *key == id) else {
        laravel::abort!(404);
    };
    if !safe_path(&path) {
        laravel::abort!(404);
    }
    storage::response(&path)
}

pub async fn remove_attachment(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, parent, id)): Params<(String, i64, i64)>,
) -> laravel::Result<Redirect> {
    let (division, all) = access(&user).await?;
    if !editable(&kind, parent, &user, &division, all).await? {
        laravel::abort!(404);
    }
    let paths = attachment_rows(&kind, parent).await?;
    let Some((_, path)) = paths.into_iter().find(|(key, _)| *key == id) else {
        laravel::abort!(404);
    };
    match kind.as_str() {
        "incoming" => {
            db::query!("DELETE FROM incoming_letter_attachments WHERE id={id} AND incoming_letter_id={parent}")
                .statement()
                .await?;
        }
        "outgoing" => {
            db::query!("DELETE FROM outgoing_letter_attachments WHERE id={id} AND outgoing_letter_id={parent}")
                .statement()
                .await?;
        }
        "minutes" => {
            db::query!("DELETE FROM meeting_minutes_attachments WHERE id={id} AND meeting_minutes_id={parent}")
                .statement()
                .await?;
        }
        _ => {
            laravel::abort!(404);
        }
    }
    if safe_path(&path) {
        let _ = storage::disk("local")?.delete(&path).await;
    }
    Ok(Redirect::to("/dashboard/letter-registry").with("status", "Lampiran dihapus."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyLetterAction {
    #[validate(required, max_length(40))]
    action: String,
    letter_id: Option<i64>,
    minutes_id: Option<i64>,
    incoming_letter_id: Option<i64>,
    outgoing_letter_id: Option<i64>,
    #[validate(max_length(32))]
    outgoing_code: Option<String>,
    #[validate(max_length(32))]
    minutes_code: Option<String>,
    #[validate(max_length(160))]
    institution_name: Option<String>,
    #[validate(max_length(160))]
    recipient_name: Option<String>,
    #[validate(max_length(64))]
    recipient_contact: Option<String>,
    #[validate(max_length(255))]
    subject: Option<String>,
    #[validate(max_length(100000))]
    letter_body: Option<String>,
    #[validate(max_length(20))]
    appointment_date: Option<String>,
    #[validate(max_length(20))]
    appointment_time: Option<String>,
    #[validate(max_length(64))]
    division_scope: Option<String>,
    #[validate(max_length(255))]
    meeting_title: Option<String>,
    #[validate(max_length(20))]
    meeting_date: Option<String>,
    #[validate(max_length(20))]
    meeting_time: Option<String>,
    #[validate(max_length(100000))]
    participants: Option<String>,
    #[validate(max_length(100000))]
    summary: Option<String>,
    #[validate(max_length(100000))]
    decisions: Option<String>,
    #[validate(max_length(100000))]
    follow_up: Option<String>,
    #[validate(max_length(100000))]
    attachment_content: Option<String>,
    #[serde(default)]
    #[validate(max_items(10), max_kilobytes(4883))]
    attachments: Vec<UploadedFile>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyLetterAction>,
) -> laravel::Result<Redirect> {
    access(&user).await?;
    let secretary_action = matches!(
        form.action.as_str(),
        "mark_incoming_read"
            | "add_outgoing_letter"
            | "edit_outgoing_letter"
            | "add_meeting_minutes"
            | "edit_meeting_minutes"
    );
    if !is_receiver(&user) && !secretary_action {
        laravel::abort!(403);
    }
    match form.action.as_str() {
        "mark_incoming_read" => {
            let Some(id) = form.letter_id.filter(|id| *id > 0) else {
                invalid!(letter_id => "ID surat tidak valid.");
            };
            return read_for(&user, id).await;
        }
        "delete_incoming_letter" | "delete_outgoing_letter" | "delete_meeting_minutes" => {
            let (kind, id) = match form.action.as_str() {
                "delete_incoming_letter" => ("incoming", form.letter_id),
                "delete_outgoing_letter" => ("outgoing", form.letter_id),
                _ => ("minutes", form.minutes_id),
            };
            let Some(id) = id.filter(|id| *id > 0) else {
                invalid!(letter_id => "ID surat tidak valid.");
            };
            return destroy_for(&user, kind, id).await;
        }
        _ => {}
    }
    let (kind, editing) = match form.action.as_str() {
        "add_outgoing_letter" => ("outgoing", false),
        "edit_outgoing_letter" => ("outgoing", true),
        "add_meeting_minutes" => ("minutes", false),
        "edit_meeting_minutes" => ("minutes", true),
        _ => {
            invalid!(action => "Aksi surat tidak dikenal.");
        }
    };
    let id = if editing {
        let id = if kind == "minutes" {
            form.minutes_id
        } else {
            form.letter_id
        };
        let Some(id) = id.filter(|id| *id > 0) else {
            invalid!(letter_id => "ID data tidak valid.");
        };
        Some(id)
    } else {
        None
    };
    let clean_date = |s: Option<String>| s.filter(|v| !v.trim().is_empty());
    let f = if kind == "outgoing" {
        LetterInput {
            attachments: form.attachments,
            attachment_content: form.attachment_content,
            kind: kind.into(),
            code: form.outgoing_code,
            institution: form.institution_name,
            contact: form.recipient_name,
            phone: form.recipient_contact,
            title: form.subject.unwrap_or_default(),
            body: form.letter_body,
            date: clean_date(form.appointment_date),
            time: clean_date(form.appointment_time),
            scope: form.division_scope.unwrap_or_default(),
            incoming: form.incoming_letter_id.filter(|id| *id > 0),
            outgoing: None,
            target: None,
            decisions: None,
            follow_up: None,
            participants: None,
        }
    } else {
        LetterInput {
            attachments: form.attachments,
            attachment_content: form.attachment_content,
            kind: kind.into(),
            code: form.minutes_code,
            title: form.meeting_title.unwrap_or_default(),
            date: clean_date(form.meeting_date),
            time: clean_date(form.meeting_time),
            scope: form.division_scope.unwrap_or_default(),
            participants: form.participants,
            body: form.summary,
            decisions: form.decisions,
            follow_up: form.follow_up,
            incoming: form.incoming_letter_id.filter(|id| *id > 0),
            outgoing: form.outgoing_letter_id.filter(|id| *id > 0),
            institution: None,
            contact: None,
            phone: None,
            target: None,
        }
    };
    if f.title.trim().is_empty()
        || f.title.len() > 255
        || f.date
            .as_deref()
            .is_some_and(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err())
    {
        invalid!(title => "Judul atau tanggal tidak valid.");
    }
    save(&user, id, f).await
}
