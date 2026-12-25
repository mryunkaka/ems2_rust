use chrono::Datelike;
use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::http::{Download, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, Params, Query, Redirect, Session, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::models::UserRh;

#[derive(Serialize)]
struct Account {
    can_edit: bool,
    protected: bool,
    id: i32,
    full_name: String,
    role: String,
    position: Option<String>,
    division: Option<String>,
    unit_code: Option<String>,
    batch: Option<i32>,
    citizen_id: Option<String>,
    medical_code: Option<String>,
    no_hp_ic: Option<String>,
    jenis_kelamin: Option<String>,
    birth: Option<String>,
    active: bool,
    verified: bool,
    all_units: bool,
    documents_verified: bool,
    resign_reason: Option<String>,
    joined: Option<String>,
    last_pharmacy_login: Option<String>,
    old_pharmacy_login: bool,
    member_status: String,
    documents: Vec<AccountDocument>,
    promotion_dates: PromotionDates,
}

#[derive(Serialize)]
struct AccountDocument {
    key: String,
    label: Option<String>,
    available: bool,
    recovered: bool,
}

pub(super) struct OtherDocument {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) path: String,
}

pub(super) fn other_documents(raw: Option<&str>) -> Vec<OtherDocument> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let parsed = serde_json::from_str::<serde_json::Value>(raw);
    let Ok(value) = parsed else {
        return vec![OtherDocument {
            id: legacy_document_id(raw),
            label: "File Lainnya".into(),
            path: raw.into(),
        }];
    };
    let items = value.get("items").unwrap_or(&value);
    let Some(items) = items.as_array() else {
        return if value.is_object() {
            Vec::new()
        } else {
            vec![OtherDocument {
                id: legacy_document_id(raw),
                label: "File Lainnya".into(),
                path: raw.into(),
            }]
        };
    };
    items
        .iter()
        .filter_map(|item| {
            let path = item.get("path")?.as_str()?.trim();
            if path.is_empty() {
                return None;
            }
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("File Lainnya");
            let id = item
                .get("id")
                .and_then(|v| match v {
                    serde_json::Value::String(s) => Some(s.trim().to_owned()),
                    serde_json::Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| legacy_document_id(path));
            Some(OtherDocument {
                id,
                label: name.into(),
                path: path.into(),
            })
        })
        .collect()
}

fn legacy_document_id(path: &str) -> String {
    let digest = sha1::Sha1::digest(path.as_bytes());
    let hex = digest.iter().take(6).map(|b| format!("{b:02x}")).collect::<String>();
    format!("legacy_{hex}")
}

#[derive(Serialize)]
struct DocumentHashEntry {
    key: String,
    label: String,
    path: String,
}

fn document_hash(fields: &std::collections::BTreeMap<String, String>, raw: Option<&str>) -> Option<String> {
    let labels = [
        ("file_ktp", "KTP"),
        ("file_sim", "SIM"),
        ("file_kta", "KTA"),
        ("file_skb", "SKB"),
        ("file_kontrak_kerja", "KONTRAK KERJA"),
        ("sertifikat_heli", "SERTIFIKAT HELI"),
        ("sertifikat_operasi", "SERTIFIKAT OPERASI"),
        ("sertifikat_operasi_plastik", "SERTIFIKAT OPERASI PLASTIK"),
        ("sertifikat_operasi_kecil", "SERTIFIKAT OPERASI KECIL"),
        ("sertifikat_operasi_besar", "SERTIFIKAT OPERASI BESAR"),
        ("sertifikat_class_co_asst", "SERTIFIKAT CLASS CO. ASST"),
        ("sertifikat_class_paramedic", "SERTIFIKAT CLASS PARAMEDIC"),
    ];
    let mut entries = Vec::new();
    for (key, label) in labels {
        if let Some(path) = fields.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            entries.push(DocumentHashEntry {
                key: key.into(),
                label: label.into(),
                path: path.into(),
            });
        }
    }
    entries.extend(other_documents(raw).into_iter().map(|doc| DocumentHashEntry {
        key: format!("other:{}", doc.id),
        label: doc.label,
        path: doc.path,
    }));
    if entries.is_empty() {
        return None;
    }
    entries.sort_by(|a, b| a.key.cmp(&b.key).then(a.path.cmp(&b.path)));
    let payload = serde_json::to_vec(&entries).ok()?;
    Some(Sha256::digest(payload).iter().map(|b| format!("{b:02x}")).collect())
}

fn private_document_available(path: &str) -> bool {
    if !(path.starts_with("managed-medical-documents/")
        || (path.starts_with("user-documents/") || path.starts_with("storage/user_docs/"))
        || path.starts_with("account-academy/"))
        || path.contains("..")
    {
        return false;
    }
    let root = std::path::Path::new("storage/app/private");
    match (root.canonicalize(), root.join(path).canonicalize()) {
        (Ok(root), Ok(file)) => file.starts_with(root) && file.is_file(),
        _ => false,
    }
}

#[derive(Serialize)]
struct PromotionDates {
    paramedic: Option<String>,
    co_asst: Option<String>,
    doctor: Option<String>,
    specialist: Option<String>,
    manager: Option<String>,
}

use crate::actions::identity_audit::{self, IdentityFinding, LocalIdentity, RemoteIdentity};

pub(super) fn medical_identity_people(payload: &serde_json::Value) -> Vec<serde_json::Value> {
    use serde_json::{Value, json};

    fn decoded(value: &Value) -> Value {
        value
            .as_str()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_else(|| value.clone())
    }

    fn person(value: &Value) -> Option<Value> {
        let nested = value.get("user").or_else(|| value.get("staff")).unwrap_or(&Value::Null);
        fn field<'a>(object: &'a Value, keys: &[&str]) -> Option<&'a str> {
            keys.iter().find_map(|key| {
                object
                    .get(*key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
        }
        let name = field(
            value,
            &["name", "full_name", "nama", "staff_name", "nama_staff", "remote_name"],
        )
        .or_else(|| field(nested, &["name", "full_name", "nama"]))
        .or_else(|| value.as_str())?
        .trim();
        if !name.get(..2).is_some_and(|prefix| prefix.eq_ignore_ascii_case("RH"))
            || !name[2..].trim_start().starts_with('-')
        {
            return None;
        }
        let name = name[2..].trim_start().trim_start_matches('-').trim();
        let (name, inline_id) = if value.is_string() {
            match name.rsplit_once('(') {
                Some((name, id)) if id.ends_with(')') => (name.trim(), Some(id[..id.len() - 1].trim())),
                _ => (name, None),
            }
        } else {
            (name, None)
        };
        let staff = field(value, &["staff_id", "kode_medis"]).or_else(|| field(nested, &["staff_id", "kode_medis"]));
        let citizen = field(value, &["citizen_id"])
            .or_else(|| field(nested, &["citizen_id"]))
            .or(inline_id);
        Some(json!({"name": name, "staff": staff, "citizen": citizen}))
    }

    let details = decoded(&payload["medical_details"]);
    let team_details = decoded(&details["tim"]);
    let team = payload.get("members").filter(|v| !v.is_null()).unwrap_or_else(|| {
        if team_details.as_array().is_some_and(|a| !a.is_empty()) {
            &team_details
        } else {
            details
                .get("members")
                .or_else(|| details.get("team"))
                .unwrap_or(&Value::Null)
        }
    });
    let mut people = Vec::new();
    for key in ["creator", "dpjp"] {
        people.extend(person(&payload[key]));
    }
    if let Some(members) = team.as_array() {
        people.extend(members.iter().filter_map(person));
    }
    for key in [
        "first_responder",
        "anestesi",
        "radiologi",
        "asisten_1",
        "asisten_2",
        "asisten_3",
        "asisten_4",
        "asisten_5",
    ] {
        people.extend(person(&team_details[key]));
    }
    people
}

async fn identity_findings(unit: &str, all: bool) -> laravel::Result<(Vec<IdentityFinding>, Option<String>)> {
    let last = db::query!("SELECT max(last_pulled_at)::text AS last FROM medical_record_integrations WHERE provider='medical_center' AND ({all} OR lower(hospital_code)=lower({unit}))")
        .select_one().await?.and_then(|r| r.try_get::<Option<String>>("last").ok().flatten());
    let payloads = db::query!(
        "SELECT CASE
        WHEN s.source_data->>'record_payload_json' IS NOT NULL
          AND m.remote_updated_at IS NOT NULL
          AND (s.source_data->>'remote_updated_at')::timestamp = m.remote_updated_at
        THEN s.source_data->>'record_payload_json' ELSE m.record_payload_json END AS record_payload_json
        FROM medical_record_integrations m
        LEFT JOIN ems2_medical_integration_source_snapshots s
          ON s.provider=lower(trim(m.provider)) AND s.hospital_code=lower(trim(m.hospital_code))
          AND s.remote_record_id=trim(m.remote_record_id)
        WHERE m.provider='medical_center' AND ({all} OR lower(m.hospital_code)=lower({unit}))"
    )
    .select()
    .await?;
    let mut people = Vec::new();
    for row in payloads {
        let raw: String = row.try_get("record_payload_json")?;
        if let Ok(payload) = serde_json::from_str(&raw) {
            people.extend(medical_identity_people(&payload).into_iter().map(|mut person| {
                person["source"] = serde_json::json!("Data rekam medis");
                person
            }));
        }
    }
    let duty = db::query!("SELECT people::text AS people FROM identity_duty_audits WHERE unit_code=lower({unit})")
        .select_one()
        .await?;
    if let Some(duty) = duty {
        let raw: String = duty.try_get("people")?;
        if let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            people.extend(rows.into_iter().map(|mut person| {
                person["source"] = serde_json::json!("Data jam kerja");
                person
            }));
        }
    }
    let remote: Vec<RemoteIdentity> = people
        .into_iter()
        .filter_map(|person| serde_json::from_value(person).ok())
        .collect();
    let local = db::query!("SELECT full_name,citizen_id,resigned_at IS NOT NULL AS resigned FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) ORDER BY id")
        .select().await?.into_iter().map(|row| -> laravel::Result<LocalIdentity> {
            Ok(LocalIdentity {
                name: row.try_get("full_name")?,
                citizen: row.try_get("citizen_id")?,
                resigned: row.try_get("resigned")?,
            })
        }).collect::<laravel::Result<Vec<_>>>()?;
    let findings = identity_audit::findings(remote, local);
    Ok((findings, last))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AccountInput {
    #[validate(required, min_length(2), max_length(100))]
    full_name: String,
    #[validate(
        required,
        one_of("trainee", "paramedic", "co_asst", "general_practitioner", "specialist")
    )]
    position: String,
    #[validate(
        required,
        one_of(
            "Staff",
            "Interviewer & Trainer",
            "Probation Manager",
            "Staff Manager",
            "Manager",
            "Assisten Manager",
            "Lead Manager",
            "Head Manager",
            "Vice Director",
            "Director"
        )
    )]
    role: String,
    #[validate(
        required,
        one_of(
            "Medis",
            "Executive",
            "Secretary",
            "Human Capital",
            "Disciplinary Committee",
            "Human Resource",
            "General Affair",
            "Medical Affair",
            "Forensic"
        )
    )]
    division: String,
    #[validate(required, one_of("roxwood", "alta"))]
    unit_code: String,
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    #[validate(max_length(30))]
    citizen_id: Option<String>,
    #[validate(max_length(20))]
    no_hp_ic: Option<String>,
    #[validate(one_of("Laki-laki", "Perempuan"))]
    jenis_kelamin: Option<String>,
    #[validate(date)]
    tanggal_lahir_ic: Option<String>,
    #[validate(date)]
    tanggal_masuk: Option<String>,
    #[validate(date)]
    tanggal_naik_paramedic: Option<String>,
    #[validate(date)]
    tanggal_naik_co_asst: Option<String>,
    #[validate(date)]
    tanggal_naik_dokter: Option<String>,
    #[validate(date)]
    tanggal_naik_dokter_spesialis: Option<String>,
    #[validate(date)]
    tanggal_join_manager: Option<String>,
    #[serde(default)]
    update_dates: bool,
    #[serde(default)]
    can_view_all_units: bool,
    #[validate(regex(r"\A[0-9]{4}\z"))]
    new_pin: Option<Password>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Lifecycle {
    #[validate(required, one_of("resign", "reactivate", "verify_documents", "clear_medical_code"))]
    action: String,
    #[validate(max_length(1000))]
    reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAccount {
    #[validate(required, regex(r"\A[0-9]{4}\z"))]
    pin: Password,
    #[validate(required, min_length(3), max_length(500))]
    reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAccountAction {
    #[serde(default)]
    action: String,
    user_id: Option<i32>,
    full_name: Option<String>,
    position: Option<String>,
    role: Option<String>,
    division: Option<String>,
    unit_code: Option<String>,
    batch: Option<i32>,
    citizen_id: Option<String>,
    no_hp_ic: Option<String>,
    jenis_kelamin: Option<String>,
    tanggal_lahir_ic: Option<String>,
    tanggal_masuk: Option<String>,
    tanggal_naik_paramedic: Option<String>,
    tanggal_naik_co_asst: Option<String>,
    tanggal_naik_dokter: Option<String>,
    tanggal_naik_dokter_spesialis: Option<String>,
    tanggal_join_manager: Option<String>,
    can_view_all_units: Option<i32>,
    new_pin: Option<Password>,
    resign_reason: Option<String>,
    reactivate_note: Option<String>,
    pin: Option<Password>,
    reason: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyAccountAction>,
) -> laravel::Result<laravel::http::Response> {
    if form.action == "add_user" {
        let account = AccountInput {
            full_name: form.full_name.unwrap_or_default().trim().to_owned(),
            position: form.position.unwrap_or_default(),
            role: form.role.unwrap_or_default(),
            division: form.division.unwrap_or_default(),
            unit_code: form.unit_code.unwrap_or_else(|| "roxwood".into()),
            batch: form.batch.filter(|v| *v != 0),
            citizen_id: None,
            no_hp_ic: None,
            jenis_kelamin: None,
            tanggal_lahir_ic: form.tanggal_lahir_ic,
            tanggal_masuk: form.tanggal_masuk,
            tanggal_naik_paramedic: None,
            tanggal_naik_co_asst: None,
            tanggal_naik_dokter: None,
            tanggal_naik_dokter_spesialis: None,
            tanggal_join_manager: None,
            update_dates: false,
            can_view_all_units: form.can_view_all_units == Some(1),
            new_pin: None,
        };
        let mut account = validate_legacy_account(account)?;
        account.full_name = crate::actions::medical_codes::display_name(&account.full_name, &account.position, None);
        return Ok(store_account(&user, &session, account, true).await?.into_response());
    }
    if form.action.is_empty() || form.action == "edit_user" {
        let id = form.user_id.filter(|id| *id > 0).or_abort(400)?;
        let account = AccountInput {
            full_name: form.full_name.unwrap_or_default().trim().to_owned(),
            position: form.position.unwrap_or_default(),
            role: form.role.unwrap_or_default(),
            division: form.division.unwrap_or_default(),
            unit_code: form.unit_code.unwrap_or_else(|| "roxwood".into()),
            batch: form.batch.filter(|v| *v != 0),
            citizen_id: form
                .citizen_id
                .map(|v| v.trim().to_ascii_uppercase())
                .filter(|v| !v.is_empty()),
            no_hp_ic: form.no_hp_ic,
            jenis_kelamin: form.jenis_kelamin.filter(|v| !v.is_empty()),
            tanggal_lahir_ic: form.tanggal_lahir_ic,
            tanggal_masuk: form.tanggal_masuk,
            tanggal_naik_paramedic: form.tanggal_naik_paramedic,
            tanggal_naik_co_asst: form.tanggal_naik_co_asst,
            tanggal_naik_dokter: form.tanggal_naik_dokter,
            tanggal_naik_dokter_spesialis: form.tanggal_naik_dokter_spesialis,
            tanggal_join_manager: form.tanggal_join_manager,
            update_dates: true,
            can_view_all_units: form.can_view_all_units == Some(1),
            new_pin: form.new_pin,
        };
        let mut account = validate_legacy_account(account)?;
        let degrees = db::query!("SELECT specialist_degrees FROM user_rh WHERE id={id}")
            .select_one()
            .await?
            .and_then(|row| row.try_get::<Option<String>>("specialist_degrees").ok().flatten());
        account.full_name =
            crate::actions::medical_codes::display_name(&account.full_name, &account.position, degrees.as_deref());
        return Ok(update_account(&user, &session, id, account).await?.into_response());
    }
    let id = form.user_id.filter(|id| *id > 0).or_abort(400)?;
    match form.action.as_str() {
        "resign" | "reactivate" | "verify_documents" | "delete_kode_medis" => {
            let action = if form.action == "delete_kode_medis" {
                "clear_medical_code".into()
            } else {
                form.action.clone()
            };
            let reason = if action == "resign" {
                form.resign_reason
            } else {
                form.reactivate_note
            };
            if reason.as_ref().is_some_and(|s| s.chars().count() > 1000) {
                invalid!(reason => "Catatan terlalu panjang.");
            }
            let response = lifecycle(
                Authenticated(user),
                session,
                Params(id),
                Valid(Lifecycle { action, reason }),
            )
            .await?;
            if form.action == "delete_kode_medis" {
                Ok(Json(serde_json::json!({"success":true})).into_response())
            } else {
                Ok(response.into_response())
            }
        }
        "delete" => {
            let pin = form.pin.or_abort(400)?;
            let reason = form
                .reason
                .filter(|s| (3..=500).contains(&s.trim().chars().count()))
                .or_abort(400)?;
            if !pin.as_str().chars().all(|c| c.is_ascii_digit()) || pin.as_str().len() != 4 {
                invalid!(pin => "PIN 4 digit wajib diisi.");
            }
            Ok(destroy(
                Authenticated(user),
                session,
                Params(id),
                Valid(DeleteAccount { pin, reason }),
            )
            .await?
            .into_response())
        }
        _ => {
            invalid!(action => "Aksi pengelolaan akun tidak dikenali.");
        }
    }
}

fn validate_legacy_account(mut form: AccountInput) -> laravel::Result<AccountInput> {
    if !(2..=100).contains(&form.full_name.chars().count())
        || !matches!(
            form.position.as_str(),
            "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
        )
        || !matches!(
            form.role.as_str(),
            "Staff"
                | "Interviewer & Trainer"
                | "Probation Manager"
                | "Staff Manager"
                | "Manager"
                | "Assisten Manager"
                | "Lead Manager"
                | "Head Manager"
                | "Vice Director"
                | "Director"
        )
        || !matches!(
            form.division.as_str(),
            "Medis"
                | "Executive"
                | "Secretary"
                | "Human Capital"
                | "Disciplinary Committee"
                | "Human Resource"
                | "General Affair"
                | "Medical Affair"
                | "Forensic"
        )
        || !matches!(form.unit_code.as_str(), "roxwood" | "alta")
        || form.batch.is_some_and(|v| !(1..=26).contains(&v))
    {
        invalid!(full_name => "Data akun tidak valid.");
    }
    for date in [
        &mut form.tanggal_lahir_ic,
        &mut form.tanggal_masuk,
        &mut form.tanggal_naik_paramedic,
        &mut form.tanggal_naik_co_asst,
        &mut form.tanggal_naik_dokter,
        &mut form.tanggal_naik_dokter_spesialis,
        &mut form.tanggal_join_manager,
    ] {
        if date.as_deref().is_some_and(str::is_empty) {
            *date = None;
        }
        if date
            .as_deref()
            .is_some_and(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").is_err())
        {
            invalid!(tanggal_lahir_ic => "Format tanggal tidak valid.");
        }
    }
    if form.citizen_id.as_ref().is_some_and(|v| {
        v.len() < 6
            || v.len() > 30
            || !v.chars().all(|c| c.is_ascii_alphanumeric())
            || !v.chars().any(|c| c.is_ascii_alphabetic())
    }) || form.no_hp_ic.as_ref().is_some_and(|v| v.chars().count() > 20)
        || form
            .jenis_kelamin
            .as_ref()
            .is_some_and(|v| !matches!(v.as_str(), "Laki-laki" | "Perempuan"))
        || form
            .new_pin
            .as_ref()
            .is_some_and(|p| p.as_str().len() != 4 || !p.as_str().chars().all(|c| c.is_ascii_digit()))
    {
        invalid!(full_name => "Identitas atau PIN tidak valid.");
    }
    Ok(form)
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params(id): Params<i32>,
    Valid(form): Valid<DeleteAccount>,
) -> laravel::Result<Redirect> {
    let (unit, _) = mutation_scope(&user, &session).await?;
    if !is_director(&user) {
        laravel::abort!(403);
    }
    if id as u64 == user.id {
        laravel::abort!(403);
    }
    if !hash::check(form.pin.as_str(), &user.password).await {
        invalid!(pin => "PIN Anda tidak sesuai.");
    }
    let deleted = db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT full_name FROM user_rh WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) FOR UPDATE")
            .select_one().await?;
        let Some(row) = row else { return Ok(false); };
        let name: String = row.try_get("full_name")?;
        if protected_name(&name) {
            laravel::abort!(403);
        }
        let history: bool = db::query!(tx,"SELECT account_has_history(u.id) OR EXISTS (SELECT 1 FROM ems_sales WHERE lower(btrim(medic_name))=lower(btrim(u.full_name)) UNION ALL SELECT 1 FROM farmasi_activity_history WHERE lower(btrim(medic_name))=lower(btrim(u.full_name)) UNION ALL SELECT 1 FROM salary WHERE lower(btrim(medic_name))=lower(btrim(u.full_name)) UNION ALL SELECT 1 FROM sales WHERE lower(btrim(medic_name))=lower(btrim(u.full_name)) UNION ALL SELECT 1 FROM user_farmasi_sessions WHERE lower(btrim(medic_name))=lower(btrim(u.full_name)) UNION ALL SELECT 1 FROM emt_doj WHERE lower(btrim(full_name))=lower(btrim(u.full_name)) UNION ALL SELECT 1 FROM sertifikat_heli_registrations WHERE lower(btrim(user_name))=lower(btrim(u.full_name))) AS history FROM user_rh u WHERE u.id={id}")
            .select_one().await?.unwrap().try_get("history")?;
        if history { return Ok(false); }
        db::query!(tx,"DELETE FROM sessions WHERE user_id={id}").statement().await?;
        db::query!(tx,"INSERT INTO account_update_logs (target_user_id,target_name,editor_user_id,editor_name,editor_role,action_type,summary) VALUES ({id},{name},{user.id}::bigint,{user.full_name},{user.role},'delete',{form.reason})").statement().await?;
        db::query!(tx,"DELETE FROM user_rh WHERE id={id}").statement().await?;
        Ok(true)
    }).await?;
    if !deleted {
        invalid!(reason => "Akun tidak ditemukan atau memiliki riwayat terkait. Gunakan Resign untuk mempertahankan riwayat.");
    }
    Ok(Redirect::to("/dashboard/user-management").with("status", "Akun dihapus dan sesi dicabut."))
}

fn is_director(user: &UserRh) -> bool {
    director_role(&user.role)
}

fn director_role(role: &str) -> bool {
    matches!(role.trim().to_ascii_lowercase().as_str(), "director" | "vice director")
}

fn protected_name(name: &str) -> bool {
    let base = crate::actions::medical_codes::base_name(name);
    if matches!(
        base.to_ascii_lowercase().as_str(),
        "programmer alta" | "programmer roxwood"
    ) {
        return true;
    }
    let normalized = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    normalized == "programmer alta"
        || normalized
            .strip_prefix("dr. ")
            .or_else(|| normalized.strip_prefix("dr "))
            .unwrap_or(&normalized)
            == "programmer roxwood"
}

pub(super) async fn scope(user: &UserRh) -> laravel::Result<(String, bool)> {
    if user.role.trim().eq_ignore_ascii_case("staff") {
        laravel::abort!(403);
    }
    let row = db::query!("SELECT coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let all = row.and_then(|r| r.try_get::<i16>("all_units").ok()).unwrap_or(0) == 1;
    Ok((
        user.unit_code.clone().unwrap_or_else(|| "roxwood".into()),
        all && is_director(user),
    ))
}

async fn session_scope(user: &UserRh, session: &Session) -> laravel::Result<(String, bool)> {
    let (_, can_manage_all) = scope(user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    Ok((unit, can_manage_all))
}

async fn mutation_scope(user: &UserRh, session: &Session) -> laravel::Result<(String, bool)> {
    let scope = session_scope(user, session).await?;
    let row = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let division: Option<String> = match row {
        Some(row) => row.try_get("division")?,
        None => {
            laravel::abort!(403);
        }
    };
    if !can_mutate_documents(user, division.as_deref()) {
        laravel::abort!(403);
    }
    Ok(scope)
}

fn can_mutate_documents(user: &UserRh, division: Option<&str>) -> bool {
    let division = crate::http::middleware::normalize_division(division.unwrap_or_default());
    let role = user.role.trim().to_ascii_lowercase();
    let interviewer = matches!(
        role.as_str(),
        "interviewer & trainer" | "interviewer and trainer" | "interviewer trainer" | "i&t" | "i & t" | "it"
    );
    !(!user.is_programmer_roxwood() && (division == "medis" || (division == "human resource" && interviewer)))
}

pub(super) fn reference_hash(path: &str) -> String {
    Sha256::digest(path.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[laravel::input]
#[validate(authenticated)]
pub struct RecoverUserDocument {
    #[validate(required, image, max_kilobytes(4096))]
    file: UploadedFile,
    #[validate(required, max_length(500))]
    reason: String,
}

pub async fn document(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params((id, name)): Params<(i32, String)>,
) -> laravel::Result<FileResponse> {
    let (unit, all) = session_scope(&user, &session).await?;
    let path = account_document_path(id, &name, &unit, all).await?;
    if private_document_available(&path) {
        return storage::response(&path);
    }
    let hash = reference_hash(&path);
    let row = db::query!("SELECT file_path FROM user_document_recoveries WHERE user_id={id} AND reference_hash={hash}")
        .select_one()
        .await?
        .or_abort(404)?;
    let recovered: String = row.try_get("file_path")?;
    if !recovered.starts_with("user-documents/recovered/") || recovered.contains("..") {
        laravel::abort!(404);
    }
    storage::response(&recovered)
}

async fn account_document_path(id: i32, name: &str, unit: &str, _all: bool) -> laravel::Result<String> {
    let other_index = name.strip_prefix("other:").and_then(|n| n.parse::<usize>().ok());
    if other_index.is_none() && !crate::http::handlers::account_settings::DOCUMENTS.contains(&name) {
        laravel::abort!(404);
    }
    let field = if other_index.is_some() { "dokumen_lainnya" } else { name };
    let row = db::query!("SELECT to_jsonb(u)->>{field} AS path FROM user_rh u WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit})")
        .select_one().await?.or_abort(404)?;
    let path: Option<String> = row.try_get("path")?;
    let path = match other_index {
        Some(index) => other_documents(path.as_deref())
            .into_iter()
            .nth(index)
            .map(|doc| doc.path),
        None => path,
    };
    path.filter(|path| !path.trim().is_empty()).or_abort(404)
}

pub async fn recover_document(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params((id, name)): Params<(i32, String)>,
    Valid(form): Valid<RecoverUserDocument>,
) -> laravel::Result<Redirect> {
    let (unit, all) = mutation_scope(&user, &session).await?;
    let original = account_document_path(id, &name, &unit, all).await?;
    if private_document_available(&original) {
        invalid!(file => "Dokumen sudah tersedia.");
    }
    if form.reason.trim().is_empty() {
        invalid!(reason => "Keterangan wajib diisi.");
    }
    let hash = reference_hash(&original);
    let existing = db::query!("SELECT id FROM user_document_recoveries WHERE user_id={id} AND reference_hash={hash}")
        .select_one()
        .await?;
    if existing.is_some() {
        invalid!(file => "Dokumen sudah dipulihkan.");
    }
    let path = form.file.store("user-documents/recovered").await?;
    let actor = user.id as i32;
    let reason = form.reason.trim();
    db::transaction(async |tx| {
        db::query!(tx, "INSERT INTO user_document_recoveries (user_id,reference_hash,file_path,reason,restored_by) VALUES ({id},{hash},{path},{reason},{actor})")
            .statement().await?;
        db::query!(tx, "UPDATE user_rh SET documents_verified_hash=NULL,documents_verified_by=NULL,documents_verified_at=NULL WHERE id={id}")
            .statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/user-management").with(
        "status",
        "Dokumen berhasil dipulihkan. Verifikasi ulang dokumen diperlukan.",
    ))
}

#[laravel::query]
pub struct UserManagementFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<UserManagementFilters>,
) -> laravel::Result<Page> {
    let (_, all) = session_scope(&user, &session).await?;
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let document_keys =
        serde_json::to_string(crate::http::handlers::account_settings::DOCUMENTS).unwrap_or_else(|_| "[]".into());
    let division_row = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let division: Option<String> = division_row.map(|r| r.try_get("division")).transpose()?.flatten();
    let can_recover = can_mutate_documents(&user, division.as_deref());
    let recoveries = db::query!("SELECT r.user_id,r.reference_hash,r.file_path FROM user_document_recoveries r JOIN user_rh u ON u.id=r.user_id WHERE lower(coalesce(u.unit_code,'roxwood'))=lower({unit})")
        .select().await?.into_iter().map(|r| -> laravel::Result<_> {
            Ok(((r.try_get::<i32>("user_id")?, r.try_get::<String>("reference_hash")?), r.try_get::<String>("file_path")?))
        }).collect::<laravel::Result<std::collections::HashMap<_,_>>>()?;
    let accounts = db::query!(
        r#"SELECT id,full_name,role,position,division,unit_code,batch,citizen_id,kode_nomor_induk_rs,no_hp_ic,
      jenis_kelamin,tanggal_lahir_ic::text AS birth,is_active,is_verified,coalesce(can_view_all_units,0) AS all_units,
      tanggal_naik_paramedic::text AS paramedic,tanggal_naik_co_asst::text AS co_asst,
      tanggal_naik_dokter::text AS doctor,tanggal_naik_dokter_spesialis::text AS specialist,
      tanggal_join_manager::text AS manager,
      documents_verified_hash,resign_reason,tanggal_masuk::text AS joined,dokumen_lainnya,
      to_char(last_farmasi_web_login_at,'DD Mon YYYY HH24:MI') AS last_login,
      coalesce(last_farmasi_web_login_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - interval '1 month',false) AS old_login,
      CASE WHEN is_active=0 THEN 'resign'
        WHEN cuti_status='active' AND cuti_start_date<=cuti_end_date
          AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date<=cuti_end_date THEN 'cuti'
        ELSE 'active' END AS member_status,
      (SELECT coalesce(jsonb_object_agg(d.key,d.value),jsonb_build_object())::text FROM jsonb_each_text(to_jsonb(user_rh)) d
       WHERE jsonb_exists({document_keys}::jsonb,d.key) AND nullif(trim(d.value),'') IS NOT NULL) AS document_keys
      FROM user_rh
      WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) ORDER BY is_active DESC,lower(full_name),id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Account> {
        let fields = serde_json::from_str::<std::collections::BTreeMap<String, String>>(&r.try_get::<String>("document_keys")?)
            .unwrap_or_default();
        let raw: Option<String> = r.try_get("dokumen_lainnya")?;
        let verified_hash: Option<String> = r.try_get("documents_verified_hash")?;
        let documents_verified = document_hash(&fields, raw.as_deref()).is_some_and(|hash| Some(hash) == verified_hash);
        let id: i32 = r.try_get("id")?;
        let document = |key: String, label: Option<String>, path: &str| {
            let recovered = recoveries.get(&(id, reference_hash(path)))
                .is_some_and(|p| p.starts_with("user-documents/recovered/") && private_document_available(p));
            AccountDocument { key, label, available: private_document_available(path) || recovered, recovered }
        };
        let mut documents: Vec<_> = fields.into_iter().map(|(key, path)| document(key, None, &path)).collect();
        documents.extend(other_documents(raw.as_deref()).into_iter().enumerate().map(|(index, doc)|
            document(format!("other:{index}"), Some(doc.label), &doc.path)));
        let full_name: String = r.try_get("full_name")?;
        let role: String = r.try_get("role")?;
        let protected = protected_name(&full_name);
        let can_edit = id as u64 != user.id && !protected
            && (is_director(&user) || (!director_role(&role) && r.try_get::<i16>("all_units")? != 1));
        Ok(Account {
            can_edit, protected, id, full_name, role,
            position: r.try_get("position")?,
            division: r.try_get("division")?,
            unit_code: r.try_get("unit_code")?,
            batch: r.try_get("batch")?,
            citizen_id: r.try_get("citizen_id")?,
            medical_code: r.try_get("kode_nomor_induk_rs")?,
            no_hp_ic: r.try_get("no_hp_ic")?,
            jenis_kelamin: r.try_get("jenis_kelamin")?,
            birth: r.try_get("birth")?,
            active: r.try_get::<i16>("is_active")? == 1,
            verified: r.try_get::<i16>("is_verified")? == 1,
            all_units: r.try_get::<i16>("all_units")? == 1,
            documents_verified,
            resign_reason: r.try_get("resign_reason")?,
            joined: r.try_get("joined")?,
            last_pharmacy_login: r.try_get("last_login")?,
            old_pharmacy_login: r.try_get("old_login")?,
            member_status: r.try_get("member_status")?,
            documents,
            promotion_dates: PromotionDates {
                paramedic: r.try_get("paramedic")?,
                co_asst: r.try_get("co_asst")?,
                doctor: r.try_get("doctor")?,
                specialist: r.try_get("specialist")?,
                manager: r.try_get("manager")?,
            },
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let can_view_identity_audit = unit.eq_ignore_ascii_case(crate::http::unit_scope::hospital());
    let (identity_findings, identity_checked) = if can_view_identity_audit {
        identity_findings(&unit, false).await?
    } else {
        (Vec::new(), None)
    };
    let duty_checked = if can_view_identity_audit {
        db::query!("SELECT to_char(checked_at,'DD Mon YYYY HH24:MI') AS checked FROM identity_duty_audits WHERE unit_code=lower({unit})")
            .select_one().await?.and_then(|row| row.try_get::<String>("checked").ok())
    } else {
        None
    };
    Ok(inertia::render(
        "UserManagement",
        props! { accounts, all, unit, identity_findings, identity_checked, duty_checked, can_view_identity_audit, can_recover, current_id => user.id, can_delete => is_director(&user) },
    ))
}

#[laravel::query]
pub struct UserExportFilters {
    #[validate(one_of("per_batch", "all"))]
    view: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of("local", "ems2"))]
    source: Option<String>,
}

struct ExportAccount {
    batch: Option<i32>,
    values: Vec<String>,
    active: bool,
}

fn export_position(value: Option<&str>) -> String {
    let raw = value.unwrap_or_default().trim();
    match super::promotion_requests::normalize_position(raw).as_str() {
        "" => "-".into(),
        "trainee" => "Trainee".into(),
        "paramedic" => "Paramedic".into(),
        "co_asst" => "Co. Asst".into(),
        "general_practitioner" => "Dokter Umum".into(),
        "specialist" => "Dokter Spesialis".into(),
        _ => raw.to_owned(),
    }
}

fn export_role(value: &str) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match normalized.as_str() {
        "" => "-",
        "staff" => "Staff",
        "interviewer & trainer" | "interviewer and trainer" | "interviewer trainer" | "i&t" | "i & t" | "it" => {
            "Interviewer & Trainer"
        }
        "probation manager" | "probation_manager" => "Probation Manager",
        "staff manager" | "assistant manager" | "assisten manager" => "Assisten Manager",
        "lead manager" => "Lead Manager",
        "manager" | "head manager" => "Head Manager",
        "vice director" => "Vice Director",
        "director" => "Director",
        _ => return value.trim().to_owned(),
    }
    .to_owned()
}

#[cfg(test)]
mod export_label_tests {
    use super::{export_position, export_role};

    #[test]
    fn normalizes_legacy_roles_and_positions() {
        assert_eq!(export_role("Staff Manager"), "Assisten Manager");
        assert_eq!(export_role("Manager"), "Head Manager");
        assert_eq!(export_role("I&T"), "Interviewer & Trainer");
        assert_eq!(export_position(Some("general_practitioner")), "Dokter Umum");
        assert_eq!(export_position(Some("(Co. Ast)")), "Co. Asst");
    }
}

fn export_documents(flags: [bool; 6], other_docs: Option<String>) -> String {
    let mut docs = Vec::new();
    for (present, label) in flags
        .into_iter()
        .zip(["KTP", "SIM", "KTA", "SKB", "Sertifikat Heli", "Sertifikat Operasi"])
    {
        if present {
            docs.push(label.to_owned());
        }
    }
    if let Some(raw) = other_docs {
        let raw = raw.trim();
        if !raw.is_empty() {
            match serde_json::from_str::<serde_json::Value>(raw) {
                Ok(value) if value.is_array() || value.get("items").is_some_and(|v| v.is_array()) => {
                    let items = value
                        .as_array()
                        .or_else(|| value.get("items").and_then(|v| v.as_array()));
                    for item in items.into_iter().flatten() {
                        if item
                            .get("path")
                            .and_then(|v| v.as_str())
                            .is_some_and(|v| !v.trim().is_empty())
                        {
                            docs.push(
                                item.get("name")
                                    .and_then(|v| v.as_str())
                                    .filter(|v| !v.trim().is_empty())
                                    .unwrap_or("File Lainnya")
                                    .trim()
                                    .to_owned(),
                            );
                        }
                    }
                }
                Ok(_) => {}
                Err(_) => docs.push("File Lainnya".into()),
            }
        }
    }
    if docs.is_empty() { "-".into() } else { docs.join(", ") }
}

fn export_tenure(joined: Option<&str>, today: chrono::NaiveDate) -> String {
    let Some(start) = joined.and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()) else {
        return "-".into();
    };
    if start > today {
        return "-".into();
    }
    let months = (today.year() - start.year()) * 12 + today.month() as i32
        - start.month() as i32
        - i32::from(today.day() < start.day());
    if months >= 12 {
        let remainder = months % 12;
        return if remainder > 0 {
            format!("{} tahun {} bulan", months / 12, remainder)
        } else {
            format!("{} tahun", months / 12)
        };
    }
    if months > 0 {
        return format!("{months} bulan");
    }
    let days = (today - start).num_days();
    if days >= 7 {
        format!("{} minggu", days / 7)
    } else {
        format!("{days} hari")
    }
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<UserExportFilters>,
) -> laravel::Result<Download> {
    export_users(&user, &session, filters, false).await
}

#[laravel::query]
pub struct LegacyUserExportFilters {
    view: Option<String>,
    unit: Option<String>,
}

pub async fn legacy_export(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<LegacyUserExportFilters>,
) -> laravel::Result<Download> {
    let view = if filters.view.as_deref() == Some("all") {
        "all"
    } else {
        "per_batch"
    };
    let unit = filters.unit.filter(|v| matches!(v.as_str(), "roxwood" | "alta"));
    export_users(
        &user,
        &session,
        UserExportFilters {
            view: Some(view.into()),
            unit,
            source: None,
        },
        true,
    )
    .await
}

async fn export_users(
    user: &UserRh,
    session: &Session,
    filters: UserExportFilters,
    legacy: bool,
) -> laravel::Result<Download> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
    let (own_unit, all) = session_scope(user, session).await?;
    let all = if legacy && !all {
        let row =
            db::query!("SELECT coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={user.id}::bigint")
                .select_one()
                .await?;
        row.and_then(|r| r.try_get::<i16>("all_units").ok()) == Some(1)
    } else {
        all
    };
    let unit = if all {
        filters.unit.unwrap_or(own_unit)
    } else {
        own_unit
    };
    let per_batch = filters.view.as_deref() != Some("all");
    let source = filters.source.as_deref() == Some("ems2");
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    let rows = db::query!(r#"WITH accounts AS (
      SELECT id,full_name,batch,position,role,division,unit_code,tanggal_masuk,no_hp_ic,is_active,resigned_at,
        last_farmasi_web_login_at,file_ktp,file_sim,file_kta,file_skb,sertifikat_heli,sertifikat_operasi,dokumen_lainnya
      FROM user_rh WHERE NOT {source}
      UNION ALL
      SELECT s.source_id,x.full_name,x.batch,x.position,x.role,x.division,s.unit_code,x.tanggal_masuk,x.no_hp_ic,x.is_active,
        x.resigned_at,x.last_farmasi_web_login_at,x.file_ktp,x.file_sim,x.file_kta,x.file_skb,
        x.sertifikat_heli,x.sertifikat_operasi,x.dokumen_lainnya
      FROM ems2_user_export_snapshots s CROSS JOIN LATERAL jsonb_to_record(s.payload) AS x(
        full_name text,batch integer,position text,role text,division text,tanggal_masuk date,no_hp_ic text,
        is_active smallint,resigned_at timestamp,last_farmasi_web_login_at timestamp,file_ktp text,file_sim text,
        file_kta text,file_skb text,sertifikat_heli text,sertifikat_operasi text,dokumen_lainnya text)
      WHERE {source}
    ) SELECT u.full_name,u.batch,u.position,u.role,u.division,u.unit_code,
      u.tanggal_masuk::text AS joined,to_char(u.tanggal_masuk,'DD Mon YYYY') AS joined_label,
      u.no_hp_ic,u.is_active,to_char(u.resigned_at,'DD Mon YYYY') AS resigned,
      nullif(trim(u.file_ktp),'') IS NOT NULL AS ktp,
      nullif(trim(u.file_sim),'') IS NOT NULL AS sim,
      nullif(trim(u.file_kta),'') IS NOT NULL AS kta,
      nullif(trim(u.file_skb),'') IS NOT NULL AS skb,
      nullif(trim(u.sertifikat_heli),'') IS NOT NULL AS heli,
      nullif(trim(u.sertifikat_operasi),'') IS NOT NULL AS operation,u.dokumen_lainnya AS other_docs,
      to_char(u.last_farmasi_web_login_at, 'DD Mon YYYY HH24:MI') AS last_login,
      u.last_farmasi_web_login_at <
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - interval '1 month' AS old_login
      FROM accounts u WHERE lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
      ORDER BY u.is_active DESC,lower(u.full_name),u.id"#).select().await?;
    let mut accounts = Vec::new();
    for row in rows {
        let name: String = row.try_get("full_name")?;
        let batch: Option<i32> = row.try_get("batch")?;
        let active = row.try_get::<i16>("is_active")? == 1;
        let joined: Option<String> = row.try_get("joined")?;
        let position: Option<String> = row.try_get("position")?;
        let division: Option<String> = row.try_get("division")?;
        let account_unit: Option<String> = row.try_get("unit_code")?;
        let phone: Option<String> = row.try_get("no_hp_ic")?;
        let resigned: Option<String> = row.try_get("resigned")?;
        let login: Option<String> = row.try_get("last_login")?;
        let old_login: Option<bool> = row.try_get("old_login")?;
        let status = if active {
            "Aktif".into()
        } else if let Some(date) = resigned {
            format!("Resign ({date})")
        } else {
            "Non-Aktif".into()
        };
        let login = login
            .map(|date| {
                format!(
                    "{date} ({})",
                    if old_login == Some(true) {
                        "Nonaktif >1 bulan"
                    } else {
                        "Aktif"
                    }
                )
            })
            .unwrap_or_else(|| "Belum pernah login (Nonaktif)".into());
        let division = match crate::http::middleware::normalize_division(division.as_deref().unwrap_or("")).as_str() {
            "" => "-".into(),
            "medis" => "Medis".into(),
            "executive" => "Executive".into(),
            "secretary" => "Secretary".into(),
            "human capital" => "Human Capital".into(),
            "human resource" => "Human Resource".into(),
            "disciplinary committee" => "Disciplinary Committee".into(),
            "general affair" => "General Affair".into(),
            "medical affair" => "Medical Affair".into(),
            "forensic" => "Forensic".into(),
            _ => division.unwrap_or_default(),
        };
        let role = export_role(&row.try_get::<String>("role")?);
        let values = vec![
            name.clone(),
            batch
                .filter(|v| *v != 0)
                .map(|v| format!("Batch {v}"))
                .unwrap_or_else(|| "Tanpa Batch".into()),
            export_position(position.as_deref()),
            role,
            division,
            if account_unit.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("alta")) {
                "Alta".into()
            } else {
                "Roxwood".into()
            },
            row.try_get::<Option<String>>("joined_label")?
                .unwrap_or_else(|| "-".into()),
            export_tenure(joined.as_deref(), now.date_naive()),
            status,
            phone.filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "-".into()),
            export_documents(
                [
                    row.try_get("ktp")?,
                    row.try_get("sim")?,
                    row.try_get("kta")?,
                    row.try_get("skb")?,
                    row.try_get("heli")?,
                    row.try_get("operation")?,
                ],
                row.try_get("other_docs")?,
            ),
            login,
        ];
        accounts.push(ExportAccount {
            batch: batch.filter(|v| *v != 0),
            values,
            active,
        });
    }
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        use std::collections::BTreeMap;
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name(if per_batch { "User Per Batch" } else { "Semua User" })?;
        let title = Format::new()
            .set_bold()
            .set_font_size(16)
            .set_font_color(Color::RGB(0x0F766E))
            .set_align(FormatAlign::Center);
        let subtitle = Format::new()
            .set_font_color(Color::RGB(0x64748B))
            .set_align(FormatAlign::Center);
        let header = Format::new()
            .set_bold()
            .set_font_color(Color::White)
            .set_background_color(Color::RGB(0x0D9488))
            .set_border(FormatBorder::Thin)
            .set_border_color(Color::RGB(0x0F766E))
            .set_align(FormatAlign::Center);
        let batch_format = Format::new()
            .set_bold()
            .set_font_size(12)
            .set_font_color(Color::RGB(0x0F766E))
            .set_background_color(Color::RGB(0xF0FDFA))
            .set_border(FormatBorder::Thin)
            .set_border_color(Color::RGB(0x99F6E4));
        let normal = Format::new()
            .set_border(FormatBorder::Thin)
            .set_border_color(Color::RGB(0xE2E8F0))
            .set_align(FormatAlign::VerticalCenter);
        let inactive = normal
            .clone()
            .set_background_color(Color::RGB(0xFEE2E2))
            .set_font_color(Color::RGB(0x7F1D1D));
        sheet.merge_range(
            0,
            0,
            0,
            12,
            if per_batch {
                "DAFTAR USER PER BATCH"
            } else {
                "DAFTAR SEMUA USER"
            },
            &title,
        )?;
        sheet.merge_range(
            1,
            0,
            1,
            12,
            &format!(
                "Unit: {}",
                if unit.eq_ignore_ascii_case("alta") {
                    "Alta"
                } else {
                    "Roxwood"
                }
            ),
            &subtitle,
        )?;
        sheet.set_row_height(0, 28)?;
        sheet.set_row_height(1, 20)?;
        sheet.set_row_height(2, 8)?;
        sheet.set_row_height(3, 26)?;
        sheet.set_zoom(85);
        sheet.set_freeze_panes(3, 0)?;
        for (col, label) in [
            "No",
            "Nama",
            "Batch",
            "Jabatan",
            "Role",
            "Division",
            "Unit",
            "Tanggal Join",
            "Durasi",
            "Status",
            "No HP IC",
            "Dokumen",
            "Login Terakhir Farmasi",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(3, col as u16, *label)?;
        }
        sheet.set_range_format(3, 0, 3, 12, &header)?;
        for (col, width) in [6., 28., 14., 20., 16., 16., 14., 14., 12., 22., 18., 35., 32.]
            .iter()
            .enumerate()
        {
            sheet.set_column_width(col as u16, *width)?;
        }
        let mut groups = BTreeMap::<(bool, i32), Vec<&ExportAccount>>::new();
        for account in &accounts {
            groups
                .entry((account.batch.is_none(), account.batch.unwrap_or(0)))
                .or_default()
                .push(account);
        }
        let mut row = 4u32;
        let write_account = |sheet: &mut rust_xlsxwriter::Worksheet,
                             row: u32,
                             index: usize,
                             account: &ExportAccount|
         -> Result<(), rust_xlsxwriter::XlsxError> {
            let format = if account.active { &normal } else { &inactive };
            sheet.write_number(row, 0, index as f64)?;
            for (col, value) in account.values.iter().enumerate() {
                sheet.write_string(row, col as u16 + 1, value)?;
            }
            sheet.set_range_format(row, 0, row, 12, format)?;
            Ok(())
        };
        if per_batch {
            for ((missing, batch), members) in &groups {
                let label = if *missing {
                    "Tanpa Batch".into()
                } else {
                    format!("Batch {batch}")
                };
                sheet.merge_range(row, 0, row, 12, &label, &batch_format)?;
                sheet.set_row_height(row, 24)?;
                row += 1;
                for (i, account) in members.iter().enumerate() {
                    write_account(sheet, row, i + 1, account)?;
                    row += 1;
                }
                row += 1;
            }
        } else {
            for (i, account) in accounts.iter().enumerate() {
                write_account(sheet, row, i + 1, account)?;
                row += 1;
            }
        }
        row += 1;
        sheet.merge_range(row, 0, row, 2, "RINGKASAN", &batch_format)?;
        let active = accounts.iter().filter(|a| a.active).count();
        for (i, (label, count)) in [
            ("Total User", accounts.len()),
            ("User Aktif", active),
            ("User Non-Aktif/Resign", accounts.len() - active),
            ("Jumlah Batch", groups.len()),
        ]
        .iter()
        .enumerate()
        {
            let r = row + i as u32 + 1;
            sheet.write_string(r, 0, *label)?;
            sheet.write_string(r, 1, ":")?;
            sheet.write_number(r, 2, *count as f64)?;
        }
        workbook.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    let filename = if legacy {
        format!(
            "manage_users_{}_{}.xlsx",
            if per_batch { "per_batch" } else { "semua" },
            now.format("%Y-%m-%d_%H-%M-%S")
        )
    } else {
        format!(
            "manage_users_{}_{}_{}.xlsx",
            if source { "ems2" } else { "rust" },
            if per_batch { "per_batch" } else { "semua" },
            now.format("%Y-%m-%d_%H-%M-%S")
        )
    };
    Ok(Download::new(filename, bytes))
}

async fn audit(id: i32, name: &str, actor: &UserRh, action: &str, summary: &str) -> laravel::Result<()> {
    db::query!(
        r#"INSERT INTO account_update_logs
      (target_user_id,target_name,editor_user_id,editor_name,editor_role,action_type,summary)
      VALUES ({id},{name},{actor.id},{actor.full_name},{actor.role},{action},{summary})"#
    )
    .statement()
    .await?;
    Ok(())
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<AccountInput>,
) -> laravel::Result<Redirect> {
    store_account(&user, &session, form, false).await
}

async fn store_account(
    user: &UserRh,
    session: &Session,
    form: AccountInput,
    legacy: bool,
) -> laravel::Result<Redirect> {
    let (unit, all) = mutation_scope(user, session).await?;
    if protected_name(&form.full_name) || (!is_director(user) && director_role(&form.role)) {
        laravel::abort!(403);
    }
    if (!all && form.unit_code != unit) || form.can_view_all_units {
        laravel::abort!(403);
    }
    let pin = match form.new_pin.as_ref() {
        Some(pin) => pin.as_str(),
        None if legacy => "0000",
        None => {
            invalid!(new_pin => "PIN 4 digit wajib diisi.");
        }
    };
    let hash = hash::make(pin).await?;
    let exists = db::query!("SELECT id FROM user_rh WHERE lower(full_name)=lower({form.full_name}) LIMIT 1")
        .select_one()
        .await?;
    if exists.is_some() {
        invalid!(full_name => "Nama sudah digunakan.");
    }
    let cross: i16 = 0;
    let row = db::query!(
        r#"INSERT INTO user_rh
      (full_name,pin,position,role,division,unit_code,batch,citizen_id,no_hp_ic,jenis_kelamin,tanggal_lahir_ic,
       can_view_all_units,is_active,is_verified,tanggal_naik_paramedic,tanggal_naik_co_asst,
       tanggal_naik_dokter,tanggal_naik_dokter_spesialis,tanggal_join_manager)
      VALUES ({form.full_name},{hash},{form.position},{form.role},{form.division},{form.unit_code},{form.batch},
       {form.citizen_id},{form.no_hp_ic},{form.jenis_kelamin},{form.tanggal_lahir_ic}::date,{cross},1,1,
       {form.tanggal_naik_paramedic}::date,{form.tanggal_naik_co_asst}::date,{form.tanggal_naik_dokter}::date,
       {form.tanggal_naik_dokter_spesialis}::date,{form.tanggal_join_manager}::date) RETURNING id"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(500);
    };
    let id: i32 = row.try_get("id")?;
    if let Some(batch) = form.batch {
        let base = crate::actions::medical_codes::base_name(&form.full_name);
        let code = crate::actions::medical_codes::generate(id, &base, batch);
        db::query!("UPDATE user_rh SET kode_nomor_induk_rs={code} WHERE id={id}")
            .statement()
            .await?;
    }
    audit(id, &form.full_name, user, "create", "Akun dibuat").await?;
    Ok(Redirect::to("/dashboard/user-management").with("status", "Akun berhasil dibuat."))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params(id): Params<i32>,
    Valid(form): Valid<AccountInput>,
) -> laravel::Result<Redirect> {
    update_account(&user, &session, id, form).await
}

async fn update_account(user: &UserRh, session: &Session, id: i32, form: AccountInput) -> laravel::Result<Redirect> {
    let (unit, all) = mutation_scope(user, session).await?;
    if protected_name(&form.full_name) || (!is_director(user) && director_role(&form.role)) {
        laravel::abort!(403);
    }
    if id as u64 == user.id || (!all && form.unit_code != unit) || form.can_view_all_units {
        laravel::abort!(403);
    }
    let row = db::query!(
        "SELECT full_name,unit_code,role,coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={id}"
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    let target_name: String = row.try_get("full_name")?;
    let target_role: String = row.try_get("role")?;
    let target_all: i16 = row.try_get("all_units")?;
    if protected_name(&target_name) || (!is_director(user) && (director_role(&target_role) || target_all == 1)) {
        laravel::abort!(403);
    }
    let target_unit: Option<String> = row.try_get("unit_code")?;
    if target_unit.as_deref().unwrap_or("roxwood") != unit {
        laravel::abort!(403);
    }
    let duplicate =
        db::query!("SELECT id FROM user_rh WHERE lower(full_name)=lower({form.full_name}) AND id<>{id} LIMIT 1")
            .select_one()
            .await?;
    if duplicate.is_some() {
        invalid!(full_name => "Nama sudah digunakan.");
    }
    let hash = match form.new_pin.as_ref() {
        Some(pin) => Some(hash::make(pin.as_str()).await?),
        None => None,
    };
    let cross: i16 = 0;
    db::transaction(async |tx| {
    db::query!(
        tx,
        r#"UPDATE user_rh SET full_name={form.full_name},position={form.position},role={form.role},
      division={form.division},unit_code={form.unit_code},batch={form.batch},citizen_id={form.citizen_id},
      no_hp_ic={form.no_hp_ic},jenis_kelamin={form.jenis_kelamin},tanggal_lahir_ic={form.tanggal_lahir_ic}::date,
      tanggal_masuk=coalesce({form.tanggal_masuk}::date,tanggal_masuk),
      tanggal_naik_paramedic=CASE WHEN {form.update_dates} THEN {form.tanggal_naik_paramedic}::date ELSE tanggal_naik_paramedic END,
      tanggal_naik_co_asst=CASE WHEN {form.update_dates} THEN {form.tanggal_naik_co_asst}::date ELSE tanggal_naik_co_asst END,
      tanggal_naik_dokter=CASE WHEN {form.update_dates} THEN {form.tanggal_naik_dokter}::date ELSE tanggal_naik_dokter END,
      tanggal_naik_dokter_spesialis=CASE WHEN {form.update_dates} THEN {form.tanggal_naik_dokter_spesialis}::date ELSE tanggal_naik_dokter_spesialis END,
      tanggal_join_manager=CASE WHEN {form.update_dates} THEN {form.tanggal_join_manager}::date ELSE tanggal_join_manager END,
      can_view_all_units={cross},pin=coalesce({hash},pin),updated_at=CURRENT_TIMESTAMP WHERE id={id}"#
    )
    .statement()
    .await?;
        if hash.is_some() {
            db::query!(tx, "UPDATE login_devices SET expires_at=CURRENT_TIMESTAMP WHERE user_id={id}")
                .statement().await?;
        }
        Ok(())
    }).await?;
    audit(
        id,
        &form.full_name,
        user,
        "edit",
        if hash.is_some() {
            "Profil dan PIN diperbarui"
        } else {
            "Profil diperbarui"
        },
    )
    .await?;
    Ok(Redirect::to("/dashboard/user-management").with("status", "Akun berhasil diperbarui."))
}

pub async fn lifecycle(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params(id): Params<i32>,
    Valid(form): Valid<Lifecycle>,
) -> laravel::Result<Redirect> {
    if form.action == "clear_medical_code" {
        let (unit, _) = session_scope(&user, &session).await?;
        if !is_director(&user) {
            laravel::abort!(403);
        }
        let row = db::query!(
            "SELECT full_name FROM user_rh WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit})"
        )
        .select_one()
        .await?
        .or_abort(404)?;
        let name: String = row.try_get("full_name")?;
        if protected_name(&name) && id as u64 != user.id {
            laravel::abort!(403);
        }
        db::query!("UPDATE user_rh SET kode_nomor_induk_rs=NULL WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit})")
            .statement().await?;
        audit(id, &name, &user, "clear_medical_code", "Kode medis dihapus").await?;
        return Ok(Redirect::to("/dashboard/user-management").with("status", "Kode medis berhasil dihapus."));
    }
    let (unit, _) = mutation_scope(&user, &session).await?;
    if id as u64 == user.id {
        laravel::abort!(403);
    }
    let row = db::query!(
        "SELECT full_name,role,coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit})"
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    let name: String = row.try_get("full_name")?;
    let target_role: String = row.try_get("role")?;
    let target_all: i16 = row.try_get("all_units")?;
    if protected_name(&name) || (!is_director(&user) && (director_role(&target_role) || target_all == 1)) {
        laravel::abort!(403);
    }
    match form.action.as_str() {
        "resign" => {
            let reason = form.reason.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let Some(reason) = reason else {
                invalid!(reason => "Alasan resign wajib diisi.");
            };
            db::transaction(async |tx| {
                db::query!(
                    tx,
                    r#"UPDATE user_rh SET is_active=0,resign_reason={reason},resigned_by={user.id}::bigint,
          resigned_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id}"#
                )
                .statement()
                .await?;
                db::query!(tx, "DELETE FROM sessions WHERE user_id={id}")
                    .statement()
                    .await?;
                db::query!(
                    tx,
                    "UPDATE login_devices SET expires_at=CURRENT_TIMESTAMP WHERE user_id={id}"
                )
                .statement()
                .await?;
                Ok(())
            })
            .await?;
        }
        "reactivate" => {
            let updated=db::query!("UPDATE user_rh SET is_active=1,resign_reason=NULL,resigned_by=NULL,resigned_at=NULL,reactivated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',reactivated_by={user.id}::bigint,reactivated_note={form.reason} WHERE id={id} AND is_verified=1 RETURNING id")
          .select_one().await?;
            if updated.is_none() {
                invalid!(action => "Verifikasi akun terlebih dahulu.");
            }
        }
        _ => {
            let keys = serde_json::to_string(crate::http::handlers::account_settings::DOCUMENTS).unwrap_or_default();
            let row = db::query!(
                r#"SELECT dokumen_lainnya,
                (SELECT coalesce(jsonb_object_agg(d.key,d.value),jsonb_build_object())::text
                 FROM jsonb_each_text(to_jsonb(u)) d
                 WHERE jsonb_exists({keys}::jsonb,d.key) AND nullif(trim(d.value),'') IS NOT NULL) AS fields
                FROM user_rh u WHERE id={id}"#
            )
            .select_one()
            .await?
            .or_abort(404)?;
            let fields: std::collections::BTreeMap<String, String> =
                serde_json::from_str(&row.try_get::<String>("fields")?).unwrap_or_default();
            let raw: Option<String> = row.try_get("dokumen_lainnya")?;
            let Some(digest) = document_hash(&fields, raw.as_deref()) else {
                invalid!(action => "Belum ada dokumen yang dapat diverifikasi.");
            };
            db::query!(
                r#"UPDATE user_rh SET documents_verified_hash={digest},documents_verified_by={user.id}::bigint,
          documents_verified_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id}"#
            )
            .statement()
            .await?;
        }
    }
    audit(
        id,
        &name,
        &user,
        &form.action,
        form.reason.as_deref().unwrap_or("Status akun diperbarui"),
    )
    .await?;
    Ok(Redirect::to("/dashboard/user-management").with("status", "Status akun diperbarui."))
}
