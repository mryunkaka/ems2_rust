use std::collections::{HashMap, HashSet};

use crate::jobs::medical_record_validation::ValidateMedicalRecord;
use laravel::db;
use serde_json::Value;
use sha2::{Digest, Sha256};

struct Record {
    id: i32,
    subject: Option<i32>,
    in_scope: bool,
    name: String,
    citizen: String,
    fields: Vec<(&'static str, &'static str, bool)>,
}

struct Finding {
    record: i32,
    subject: Option<i32>,
    rule: &'static str,
    severity: &'static str,
    message: String,
    recommendation: String,
}

pub async fn refresh(unit: &str) -> laravel::Result<()> {
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext('medical-record-validation:' || lower({unit})))")
            .statement().await?;
        let rows = db::query!(tx, r#"
            SELECT r.id, r.doctor_id AS subject,
              lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit}) AS in_scope,
              coalesce(r.source_provider,'') AS provider,
              coalesce(r.remote_payload_json,'') AS payload,
              coalesce(r.remote_dpjp_json,'') AS dpjp,
              coalesce(r.remote_medical_details_json,'') AS details,
              coalesce(r.remote_assistants_json,'') AS assistants,
              coalesce(r.patient_name,'') AS patient_name,
              coalesce(r.patient_occupation,'') AS occupation,
              coalesce(r.patient_dob::text,'') AS dob,
              coalesce(r.patient_gender,'') AS gender,
              coalesce(d.full_name,'') AS doctor,
              coalesce(c.full_name,'') AS creator,
              coalesce(r.operasi_type,'') AS operation_type,
              coalesce(r.patient_citizen_id,'') AS citizen_id,
              coalesce(r.jenis_operasi,'') AS operation,
              (r.assistant_id IS NOT NULL OR EXISTS
                (SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id)) AS assistant
            FROM medical_records r
            LEFT JOIN user_rh d ON d.id=r.doctor_id
            LEFT JOIN user_rh c ON c.id=r.created_by
            WHERE coalesce(r.visibility_scope,'standard')='standard'
              AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7)
        "#).select().await?;
        let mut records = Vec::new();
        for row in rows {
            let remote = row.try_get::<String>("provider")? == "medical_center";
            let payload = parse_json(&row.try_get::<String>("payload")?);
            let details = parse_json(&row.try_get::<String>("details")?);
            let dpjp = parse_json(&row.try_get::<String>("dpjp")?);
            let assistants = parse_json(&row.try_get::<String>("assistants")?);
            let mut fields = Vec::new();
            let mut name = String::new();
            let mut citizen = String::new();
            for (key, label, column, paths) in [
                ("patient_name", "nama pasien", "patient_name", &["nama_pasien", "patient_name"][..]),
                ("patient_occupation", "pekerjaan pasien", "occupation", &["pekerjaan", "occupation", "patient.occupation"][..]),
                ("patient_dob", "tanggal lahir pasien", "dob", &[][..]),
                ("patient_gender", "jenis kelamin pasien", "gender", &["jenis_kelamin", "gender", "patient_gender", "sex", "jenis_kelamin_pasien"][..]),
                ("doctor_name", "nama DPJP", "doctor", &[][..]),
                ("creator_name", "nama petugas input", "creator", &[][..]),
                ("operasi_type", "jenis operasi (mayor/minor)", "operation_type", &["jenis_operasi", "operasi_type", "operation_type", "operation_level"][..]),
                ("patient_citizen_id", "Citizen ID pasien", "citizen_id", &["citizen_id", "patient_citizen_id", "ktp", "patient.citizen_id"][..]),
                ("jenis_operasi", "nama tindakan/operasi", "operation", &["tindakan_operasi", "nama_tindakan", "operation_name", "procedure_name"][..]),
            ] {
                let mut value: String = row.try_get(column)?;
                if remote && value.trim().is_empty() {
                    value = match key {
                        "doctor_name" => person_name(&dpjp),
                        "creator_name" => person_name(payload.get("creator")
                            .or_else(|| details.get("creator"))
                            .or_else(|| details.get("tim").and_then(|v| v.get("first_responder")))
                            .unwrap_or(&Value::Null)),
                        _ => remote_field(&payload, paths),
                    };
                    if key == "patient_gender" && !value.is_empty() {
                        let gender = value.to_lowercase().replace(['-', '_', ' '], "");
                        value = match gender.as_str() {
                            "male" | "pria" | "l" | "lakilaki" => "Laki-laki".into(),
                            "female" | "wanita" | "p" | "perempuan" => "Perempuan".into(),
                            _ => String::new(),
                        };
                    }
                }
                if key == "patient_name" { name = value.trim().to_lowercase(); }
                if key == "patient_citizen_id" {
                    citizen = value.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
                }
                fields.push((key, label, is_missing(&value)));
            }
            let has_assistant = row.try_get::<bool>("assistant")? || (remote && match &assistants {
                Value::Array(a) => !a.is_empty(),
                Value::Object(o) => !o.is_empty(),
                _ => false,
            });
            fields.push(("assistant_id", "nama asisten operasi", !has_assistant));
            records.push(Record {
                id: row.try_get("id")?, subject: row.try_get("subject")?,
                in_scope: row.try_get("in_scope")?,
                name, citizen, fields,
            });
        }
        let mut findings = Vec::new();
        let mut buckets: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, record) in records.iter().enumerate() {
            for &(field, label, missing) in &record.fields {
                if !record.in_scope || !missing { continue; }
                let rule = match field {
                    "patient_name" => "field_missing_patient_name",
                    "patient_occupation" => "field_missing_patient_occupation",
                    "patient_dob" => "field_missing_patient_dob",
                    "patient_gender" => "field_missing_patient_gender",
                    "doctor_name" => "field_missing_doctor_name",
                    "creator_name" => "field_missing_creator_name",
                    "operasi_type" => "field_missing_operasi_type",
                    "patient_citizen_id" => "field_missing_patient_citizen_id",
                    "jenis_operasi" => "field_missing_jenis_operasi",
                    _ => "field_missing_assistant_id",
                };
                let mut capitalized = label.to_owned();
                capitalized.replace_range(..1, &label[..1].to_uppercase());
                findings.push(Finding {
                    record: record.id, subject: record.subject, rule, severity: "administrative",
                    message: format!("{capitalized} belum diisi pada rekam medis."),
                    recommendation: format!("Minta petugas terkait melengkapi {label} pada data rekam medis."),
                });
            }
            if !record.citizen.is_empty() {
                let mut signatures = HashSet::from([record.citizen.clone()]);
                for (offset, _) in record.citizen.char_indices() {
                    let mut signature = record.citizen.clone();
                    signature.remove(offset);
                    signatures.insert(signature);
                }
                for signature in signatures { buckets.entry(signature).or_default().push(index); }
            }
        }
        let mut checked = HashSet::new();
        let mut duplicate_rules = HashSet::new();
        for bucket in buckets.values() {
            for (position, &left) in bucket.iter().enumerate() {
                for &right in &bucket[position + 1..] {
                    let pair = (left.min(right), left.max(right));
                    if left == right || !checked.insert(pair) { continue; }
                    let a = &records[left];
                    let b = &records[right];
                    if a.name == b.name { continue; }
                    let exact = a.citizen == b.citizen;
                    if !exact && (a.citizen.len().min(b.citizen.len()) < 6 || !within_one_edit(&a.citizen, &b.citizen)) { continue; }
                    let rule = if exact { "citizen_id_duplicate" } else { "citizen_id_similar" };
                    let message = if exact {
                        "Citizen ID yang sama tercatat pada pasien dengan nama berbeda."
                    } else {
                        "Citizen ID ini sangat mirip dengan ID pasien lain yang namanya berbeda. Periksa kemungkinan salah ketik."
                    };
                    for record in [a, b] {
                        if record.in_scope && duplicate_rules.insert((record.id, rule)) {
                            findings.push(Finding {
                                record: record.id, subject: record.subject, rule, severity: "review",
                                message: message.to_owned(),
                                recommendation: "Cocokkan Citizen ID dengan dokumen pasien sebelum diperbaiki.".to_owned(),
                            });
                        }
                    }
                }
            }
        }
        let active: HashSet<_> = findings.iter().map(|f| (f.record, f.rule.to_owned())).collect();
        for f in findings {
            db::query!(tx, r#"INSERT INTO medical_record_validation_findings
                (medical_record_id,subject_user_id,rule_key,source,severity,finding,recommendation)
                VALUES ({f.record},{f.subject},{f.rule},'offline',{f.severity},{f.message},{f.recommendation})
                ON CONFLICT (medical_record_id,rule_key) DO UPDATE SET
                subject_user_id=excluded.subject_user_id,severity=excluded.severity,
                finding=excluded.finding,recommendation=excluded.recommendation,
                status=CASE WHEN medical_record_validation_findings.status='resolved' THEN 'pending'
                    ELSE medical_record_validation_findings.status END
                WHERE medical_record_validation_findings.source='offline'"#).statement().await?;
        }
        let existing = db::query!(tx, r#"SELECT f.id,f.medical_record_id,f.rule_key
            FROM medical_record_validation_findings f JOIN medical_records r ON r.id=f.medical_record_id
            LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
            WHERE f.source='offline' AND f.status='pending'
            AND coalesce(r.visibility_scope,'standard')='standard'
            AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit})
            AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7)"#)
            .select().await?;
        for row in existing {
            let record: i32 = row.try_get("medical_record_id")?;
            let rule: String = row.try_get("rule_key")?;
            if !active.contains(&(record, rule)) {
                let id: i64 = row.try_get("id")?;
                db::query!(tx, "UPDATE medical_record_validation_findings SET status='resolved' WHERE id={id} AND status='pending'").statement().await?;
            }
        }
        Ok(())
    }).await
}

fn parse_json(value: &str) -> Value {
    serde_json::from_str(value).unwrap_or(Value::Null)
}

fn person_name(person: &Value) -> String {
    if let Some(name) = person.as_str() {
        return name.trim().to_owned();
    }
    for source in [person, &person["user"], &person["staff"]] {
        for key in ["name", "full_name", "nama", "staff_name", "nama_staff", "remote_name"] {
            if let Some(name) = source[key].as_str().filter(|s| !s.trim().is_empty()) {
                return name.trim().to_owned();
            }
        }
    }
    String::new()
}

fn remote_field(payload: &Value, paths: &[&str]) -> String {
    let details = &payload["medical_details"];
    let sources = [
        payload,
        details,
        &details["pasien"],
        &details["patient"],
        &details["tindakan"],
        &details["operasi"],
        &details["operation"],
        &details["anestesi"],
        &details["ttv"],
        &details["anamnesis"],
        &details["penunjang"],
    ];
    for source in sources {
        for path in paths {
            let value = path.split('.').fold(source, |value, key| &value[key]);
            if let Some(text) = value.as_str().filter(|s| !s.trim().is_empty()) {
                return text.trim().to_owned();
            }
        }
    }
    String::new()
}

fn is_missing(value: &str) -> bool {
    let mut in_tag = false;
    let plain: String = value
        .chars()
        .filter(|&c| match c {
            '<' => {
                in_tag = true;
                false
            }
            '>' if in_tag => {
                in_tag = false;
                false
            }
            _ => !in_tag,
        })
        .collect();
    matches!(plain.trim().to_lowercase().as_str(), "" | "-" | "n/a" | "null")
}

fn within_one_edit(left: &str, right: &str) -> bool {
    let a = left.as_bytes();
    let b = right.as_bytes();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else {
            edits += 1;
            if edits > 1 {
                return false;
            }
            if short.len() == long.len() {
                i += 1;
            }
            j += 1;
        }
    }
    edits + (long.len() - j) <= 1
}

pub async fn enqueue_validation(record_filter: Option<i32>, preferred: Option<i32>) -> laravel::Result<usize> {
    let requests = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(875321904)").statement().await?;
        let ready: bool = db::query!(tx, r#"SELECT EXISTS (
            SELECT 1 FROM system_ai_settings WHERE is_enabled=1 AND
            ((provider='gemini' AND coalesce(gemini_api_key,'')<>'') OR
             (provider='openai_compatible' AND coalesce(custom_api_key,'')<>''))
            ) AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1
              AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS ready"#)
            .select_one().await?.unwrap().try_get("ready")?;
        if !ready { return Ok(Vec::new()); }
        let capacity: i64 = db::query!(tx, "SELECT greatest(0,least(100,coalesce((SELECT ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1),0) - count(*)))::bigint AS available FROM system_ai_request_queue WHERE status='queued'")
            .select_one().await?.unwrap().try_get("available")?;
        let rows = db::query!(tx, r#"SELECT r.id, actor.id AS actor FROM medical_records r
            LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
            JOIN LATERAL (SELECT u.id FROM user_rh u WHERE u.is_active=1 AND u.is_verified=1
                AND lower(coalesce(u.unit_code,'roxwood'))=lower(coalesce(d.unit_code,c.unit_code,'roxwood'))
                AND (lower(replace(coalesce(u.division,''),' ',''))='medicalaffair'
                  OR (u.id={preferred} AND lower(trim(u.full_name)) IN ('programmer roxwood','dr. programmer roxwood')))
                ORDER BY CASE WHEN u.id={preferred} THEN 0 ELSE 1 END,u.id LIMIT 1) actor ON true
            WHERE ({record_filter}::integer IS NULL OR r.id={record_filter}) AND coalesce(r.visibility_scope,'standard')='standard'
            AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7)
            AND (SELECT count(*) FROM system_ai_request_queue q WHERE q.job_type='medical_record_validation'
                AND q.references_json::jsonb->>'record_id'=r.id::text) < 2
            AND NOT EXISTS (SELECT 1 FROM system_ai_request_queue q WHERE q.job_type='medical_record_validation'
                AND q.references_json::jsonb->>'record_id'=r.id::text AND q.status IN ('queued','running'))
            AND NOT EXISTS (SELECT 1 FROM medical_record_validation_findings f WHERE f.medical_record_id=r.id AND f.source='ai' AND f.rule_key LIKE 'ai_v2_%')
            ORDER BY r.created_at DESC LIMIT {capacity}"#).select().await?;
        let mut requests = Vec::new();
        for row in rows {
            let record: i32 = row.try_get("id")?;
            let actor: i32 = row.try_get("actor")?;
            let hash = Sha256::digest(format!("medical-record-validation-v2:{record}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
            let count: i64 = db::query!(tx, "SELECT count(*) AS count FROM system_ai_request_queue WHERE job_type='medical_record_validation' AND dedupe_key={hash}")
                .select_one().await?.unwrap().try_get("count")?;
            let daily: i64 = db::query!(tx, "SELECT count(*) AS count FROM system_ai_request_queue WHERE requester_id={actor} AND queued_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)::timestamp")
                .select_one().await?.unwrap().try_get("count")?;
            let limit: i32 = db::query!(tx, "SELECT daily_request_limit FROM system_ai_settings ORDER BY id LIMIT 1")
                .select_one().await?.unwrap().try_get("daily_request_limit")?;
            if count >= 2 || (limit > 0 && daily >= i64::from(limit)) { continue; }
            let refs = serde_json::json!({"record_id":record,"requester_id":actor}).to_string();
            let inserted = db::query!(tx, r#"INSERT INTO system_ai_request_queue
                (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key)
                VALUES ('medical_record_validation',{actor},'Validasi awal rekam medis',{refs},{hash},{hash})
                ON CONFLICT (active_dedupe_key) DO NOTHING RETURNING id"#).select_one().await?;
            if let Some(row) = inserted {
                requests.push((row.try_get::<i64>("id")?, record, actor));
            }
        }
        Ok(requests)
    }).await?;
    let count = requests.len();
    for (request_id, record_id, actor_id) in requests {
        if (ValidateMedicalRecord {
            request_id,
            record_id,
            actor_id,
        })
        .dispatch()
        .on_queue("interviews")
        .await
        .is_err()
        {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={request_id}").statement().await?;
        }
    }
    Ok(count)
}
