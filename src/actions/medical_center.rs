use laravel::db;
use serde_json::{Value, json};

fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        Value::Array(items) => items
            .iter()
            .map(text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(items) => items
            .values()
            .map(text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn decoded_array(value: &Value) -> Value {
    let decoded = match value {
        Value::String(raw) => serde_json::from_str(raw).unwrap_or(Value::Null),
        _ => value.clone(),
    };
    if decoded.is_array() || decoded.is_object() {
        decoded
    } else {
        json!({})
    }
}

fn decoded_field(sources: &[&Value], keys: &[&str]) -> Value {
    for source in sources {
        for key in keys {
            let value = &source[*key];
            if !value.is_null() {
                return decoded_array(value);
            }
        }
    }
    json!({})
}

fn field(sources: &[&Value], names: &[&str]) -> String {
    for source in sources {
        for name in names {
            if source[*name].is_object() {
                continue;
            }
            let value = text(&source[*name]);
            if !value.is_empty() {
                return value;
            }
        }
    }
    String::new()
}

fn clinical_value_text(value: &Value) -> String {
    fn label(key: &str) -> String {
        key.replace(['_', '-'], " ")
            .split(' ')
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    match value {
        Value::Object(values) => values
            .iter()
            .filter_map(|(key, value)| {
                let text = clinical_value_text(value);
                (!text.is_empty()).then(|| format!("{}: {text}", label(key)))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Array(values) => values
            .iter()
            .map(clinical_value_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Bool(true) => "1".to_owned(),
        _ => text(value),
    }
}

fn anamnesis_text(sources: &[&Value]) -> String {
    for source in sources {
        for key in [
            "anamnesis_keluhan",
            "anamnesis",
            "keluhan_utama",
            "complaint",
            "chief_complaint",
        ] {
            let value = &source[key];
            if !value.is_null() && value.as_str() != Some("") {
                return clinical_value_text(value);
            }
        }
    }
    String::new()
}

fn clinical_list(sources: &[&Value], keys: &[&str]) -> String {
    for source in sources {
        for key in keys {
            let value = &source[*key];
            if !value.is_null() && value.as_str() != Some("") {
                return list_text(value);
            }
        }
    }
    String::new()
}

fn limited(value: String, size: usize) -> Option<String> {
    let value = value.chars().take(size).collect::<String>();
    if value.is_empty() { None } else { Some(value) }
}

fn person_ids(person: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    for source in [person, &person["user"], &person["staff"]] {
        for key in ["citizen_id", "staff_id", "kode_medis"] {
            let id = text(&source[key]).to_uppercase();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

// Medical Center may put an email in the assistant label. Only the same
// record's unique team member can supply the staff ID used for account lookup.
fn assistant_ids(person: &Value, team: &[Value], unit: &str) -> Vec<String> {
    let ids = person_ids(person);
    if !ids.is_empty() {
        return ids;
    }
    let label = person.as_str().or_else(|| person["name"].as_str()).unwrap_or("").trim();
    let label = if let Some((base, hospital)) = label.strip_suffix(']').and_then(|s| s.rsplit_once(" [")) {
        if !hospital.trim().eq_ignore_ascii_case(unit) {
            return Vec::new();
        }
        base
    } else {
        label
    };
    let name = label
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .map_or(label, |(name, _)| name);
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let key = normalize(name);
    if key.is_empty() {
        return Vec::new();
    }
    let mut matches = team.iter().filter(|m| normalize(&text(&m["name"])) == key);
    match (matches.next(), matches.next()) {
        (Some(member), None) => person_ids(member),
        _ => Vec::new(),
    }
}

async fn staff_id(ids: &[String], unit: &str) -> laravel::Result<Option<i32>> {
    if ids.is_empty() {
        return Ok(None);
    }
    let values = serde_json::to_string(ids).unwrap_or_default();
    let rows = db::query!("SELECT id FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) AND upper(trim(citizen_id)) IN (SELECT jsonb_array_elements_text({values}::jsonb))")
        .select().await?;
    if rows.len() == 1 {
        Ok(Some(rows[0].try_get("id")?))
    } else {
        Ok(None)
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
        .replace('\n', "<br />\n")
}

pub(crate) fn list_text(value: &Value) -> String {
    fn collect(value: &Value, items: &mut Vec<String>) {
        match value {
            Value::Array(values) => values.iter().for_each(|value| collect(value, items)),
            Value::Object(values) => values.values().for_each(|value| collect(value, items)),
            Value::String(_) | Value::Number(_) | Value::Bool(_) => {
                let item = match value {
                    Value::Bool(true) => "1".to_owned(),
                    Value::Bool(false) => String::new(),
                    _ => text(value),
                };
                if !item.is_empty() && !items.contains(&item) {
                    items.push(item);
                }
            }
            _ => {}
        }
    }
    let mut items = Vec::new();
    collect(value, &mut items);
    items.join("\n")
}

fn aldrete_text(anesthesia: &Value) -> String {
    [
        ("Kesadaran", "score_kesadaran"),
        ("Motorik", "score_motorik"),
        ("Mual/Muntah", "score_mual"),
        ("Tekanan Darah", "score_td"),
        ("Pernapasan", "score_pernapasan"),
        ("Warna Kulit", "score_warna_kulit"),
    ]
    .iter()
    .map(|(label, key)| {
        let value = match &anesthesia[*key] {
            Value::String(_) | Value::Number(_) => text(&anesthesia[*key]),
            Value::Bool(true) => "1".to_owned(),
            _ => String::new(),
        };
        format!("{label}: {}", if value.is_empty() { "-" } else { &value })
    })
    .collect::<Vec<_>>()
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::{aldrete_text, anamnesis_text, clinical_list, decoded_field};
    use serde_json::json;

    #[test]
    fn clinical_details_decode_json_and_use_legacy_aliases() {
        let record = json!({"medical_details": "{\"patient\":{\"nama_pasien\":\"Pasien Uji\"}}"});
        let details = decoded_field(&[&record], &["medical_details"]);
        let patient = decoded_field(&[&details, &record], &["pasien", "patient"]);
        assert_eq!(patient, json!({"nama_pasien": "Pasien Uji"}));
        assert_eq!(
            decoded_field(
                &[&json!({"pasien": "invalid", "patient": {"name": "B"}})],
                &["pasien", "patient"]
            ),
            json!({})
        );
    }

    #[test]
    fn clinical_lists_preserve_nested_items_and_remove_duplicates() {
        let record = json!({"steps": ["Insisi", ["Evaluasi", "Insisi"], null]});
        let fallback = json!({"steps": "Fallback"});
        assert_eq!(clinical_list(&[&record, &fallback], &["steps"]), "Insisi\nEvaluasi");
        assert_eq!(clinical_list(&[&json!({"steps": []}), &fallback], &["steps"]), "");
    }

    #[test]
    fn aldrete_text_preserves_all_components_and_missing_values() {
        assert_eq!(
            aldrete_text(&json!({"score_kesadaran": 2, "score_motorik": 0, "score_mual": " 1 "})),
            "Kesadaran: 2\nMotorik: 0\nMual/Muntah: 1\nTekanan Darah: -\nPernapasan: -\nWarna Kulit: -"
        );
        assert_eq!(
            aldrete_text(&json!(null)),
            "Kesadaran: -\nMotorik: -\nMual/Muntah: -\nTekanan Darah: -\nPernapasan: -\nWarna Kulit: -"
        );
    }

    #[test]
    fn anamnesis_preserves_nested_labels_and_source_priority() {
        let record = json!({"anamnesis": {
            "keluhan_utama": "Nyeri",
            "riwayat-dahulu": {"demam": 2, "catatan": "Istirahat"},
            "tambahan": ["A", "", "B"]
        }});
        let details = json!({"anamnesis_keluhan": "Sumber kedua"});
        assert_eq!(
            anamnesis_text(&[&record, &details]),
            "Keluhan Utama: Nyeri\nRiwayat Dahulu: Demam: 2\nCatatan: Istirahat\nTambahan: A\nB"
        );
        assert_eq!(anamnesis_text(&[&json!({"anamnesis": ""}), &details]), "Sumber kedua");
    }
}

pub fn clinical_report(mapped: &serde_json::Map<String, Value>) -> String {
    let sections = [
        (
            "ANAMNESIS & RIWAYAT KESEHATAN",
            vec![
                ("Anamnesis / Keluhan Utama", "remote_anamnesis"),
                ("Diagnosis Utama", "remote_diagnosis"),
                ("Riwayat Penyakit Dahulu", "remote_past_medical_history"),
                ("Riwayat Penyakit Keluarga", "remote_family_history"),
                ("Riwayat Alergi", "remote_allergy_history"),
                ("Riwayat Pengobatan", "remote_medication_history"),
            ],
        ),
        (
            "PEMERIKSAAN FISIK & TANDA VITAL",
            vec![
                ("Keadaan Umum", "remote_general_condition"),
                ("Kesadaran / GCS", "remote_gcs"),
                ("Tekanan Darah", "remote_blood_pressure"),
                ("Nadi", "remote_pulse"),
                ("Respirasi (RR)", "remote_respiratory_rate"),
                ("Suhu", "remote_temperature"),
                ("Saturasi O2", "remote_oxygen_saturation"),
            ],
        ),
        (
            "TINDAKAN / OPERASI",
            vec![
                ("Nama Tindakan", "remote_operation_name"),
                ("Waktu Mulai", "remote_operation_start_at"),
                ("Waktu Selesai", "remote_operation_end_at"),
                ("Langkah-Langkah Tindakan", "remote_operation_steps"),
                ("Hasil Operasi", "remote_operation_result"),
            ],
        ),
        (
            "ANESTESI, OBAT, DAN PEMULIHAN",
            vec![
                ("Jenis Anestesi", "remote_anesthesia_type"),
                ("Petugas Anestesi", "remote_anesthesia_officer"),
                ("Obat Pra-Operasi", "remote_preop_medications"),
                (
                    "Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)",
                    "remote_postop_medications",
                ),
                ("Aldrete Score", "remote_aldrete"),
            ],
        ),
        (
            "PENUNJANG DAN SARAN",
            vec![
                ("Hasil Laboratorium", "remote_laboratory_result"),
                ("Hasil Radiologi / X-Ray", "remote_radiology_result"),
                ("Obat-Obatan Post Operasi", "remote_supporting_medications"),
                ("Saran dan Anjuran Dokter", "remote_postop_advice"),
            ],
        ),
    ];
    let mut report = String::from("<h1>REKAM MEDIS MEDICAL CENTER</h1>");
    for (heading, fields) in sections {
        report.push_str(&format!("<h2>{}</h2>", escape(heading)));
        for (label, key) in fields {
            let value = mapped
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("-");
            report.push_str(&format!("<p><strong>{}:</strong> {}</p>", escape(label), escape(value)));
        }
    }
    report
}

pub async fn sync_mirror(
    record: &Value,
    unit: &str,
    event: Option<&str>,
    created: Option<&str>,
    updated: Option<&str>,
    insert_only: bool,
) -> laravel::Result<bool> {
    if !unit.eq_ignore_ascii_case("roxwood") {
        return Ok(false);
    }
    let id = text(&record["id"]);
    let details = decoded_field(&[record], &["medical_details"]);
    let patient = decoded_field(&[&details, record], &["pasien", "patient"]);
    let operation = decoded_field(&[&details, record], &["tindakan", "operasi", "operation"]);
    let vitals = decoded_field(&[&details], &["ttv", "tanda_vital", "vital_signs"]);
    let history = decoded_field(&[&details], &["anamnesis", "riwayat", "history"]);
    let anesthesia = decoded_field(&[&details], &["anestesi", "anesthesia"]);
    let supporting = decoded_field(&[&details], &["penunjang", "supporting"]);
    let sources = [
        record,
        &details,
        &patient,
        &operation,
        &anesthesia,
        &vitals,
        &history,
        &supporting,
    ];
    let name = field(&sources, &["nama_pasien", "patient_name"]);
    if id.is_empty() || id.len() > 100 || name.is_empty() || name.chars().count() > 100 {
        return Ok(false);
    }
    let event_date = event.and_then(|s| s.get(..10)).map(|s| s.replace('-', ""));
    let Some(date) = event_date else {
        return Ok(false);
    };
    let number = limited(
        field(
            &sources,
            &[
                "no_rekam_medis",
                "nomor_rekam_medis",
                "medical_record_number",
                "medical_record_no",
                "record_number",
                "record_code",
                "no_rm",
            ],
        ),
        100,
    );
    let code = number.clone().unwrap_or_else(|| format!("MR-{date}-{id}"));
    if code.chars().count() > 100 {
        return Ok(false);
    }
    let procedure = field(
        &sources,
        &["tindakan_operasi", "nama_tindakan", "operation_name", "procedure_name"],
    );
    let classification = format!(
        "{} {procedure}",
        field(
            &sources,
            &["jenis_operasi", "operasi_type", "operation_type", "operation_level"]
        )
    )
    .to_lowercase();
    let major = !classification.contains("minor")
        && !classification.contains("kecil")
        && ["major", "mayor", "besar", "orif", "laparotomi", "kraniotomi"]
            .iter()
            .any(|s| classification.contains(s));
    let gender = field(
        &sources,
        &[
            "jenis_kelamin",
            "gender",
            "patient_gender",
            "sex",
            "jenis_kelamin_pasien",
        ],
    )
    .to_lowercase()
    .replace(['-', '_', ' '], "");
    let gender = match gender.as_str() {
        "lakilaki" | "male" | "pria" | "l" => Some("Laki-laki"),
        "perempuan" | "female" | "wanita" | "p" => Some("Perempuan"),
        _ => None,
    };
    let dob = field(&sources, &["dob", "patient_dob", "tanggal_lahir"]);
    let dob = chrono::NaiveDate::parse_from_str(&dob, "%Y-%m-%d")
        .ok()
        .map(|d| d.to_string());
    let team_details = &details["tim"];
    let team = record["members"]
        .as_array()
        .or_else(|| team_details.as_array())
        .cloned()
        .unwrap_or_default();
    let mut dpjp = [&record["dpjp"], &details["dpjp"]]
        .into_iter()
        .find(|v| !v.is_null() && !text(v).is_empty())
        .cloned()
        .unwrap_or(Value::Null);
    if dpjp.is_null() {
        for source in [record, &details, team_details] {
            for key in ["dokter_dpjp", "doctor_dpjp", "dokter", "doctor", "dpjp_name"] {
                if !source[key].is_null() && !text(&source[key]).is_empty() {
                    dpjp = source[key].clone();
                    break;
                }
            }
            if !dpjp.is_null() {
                break;
            }
        }
    }
    if dpjp.is_null() {
        for member in &team {
            let role = field(
                &[member],
                &["role", "peran", "position", "jabatan", "type", "role_name"],
            )
            .to_lowercase();
            if role.contains("dpjp") || role.contains("penanggung jawab") {
                dpjp = member.clone();
                break;
            }
        }
    }
    let creator_value = &record["creator"];
    if dpjp.is_null() && text(&record["poin"]["dpjp"]).parse::<f64>().unwrap_or(0.0) > 0.0 {
        let creator_ids = person_ids(creator_value);
        if !creator_ids.is_empty()
            && team
                .iter()
                .any(|m| person_ids(m).iter().any(|id| creator_ids.contains(id)))
        {
            dpjp = creator_value.clone();
        }
    }
    let doctor = staff_id(&person_ids(&dpjp), unit).await?;
    let mut creator = staff_id(&person_ids(creator_value), unit).await?;
    if creator.is_none() {
        creator = staff_id(&person_ids(&team_details["first_responder"]), unit).await?;
    }
    let mut assistants = Vec::new();
    let mut remote_assistants = Vec::new();
    let mut candidates = Vec::new();
    for key in ["asisten_1", "asisten_2", "asisten_3", "asisten_4", "asisten_5"] {
        if !team_details[key].is_null() {
            candidates.push(team_details[key].clone());
        }
    }
    for source in [record, &details, team_details] {
        for key in ["assistants", "asisten", "assistant"] {
            let value = &source[key];
            if let Some(list) = value.as_array() {
                candidates.extend(list.iter().cloned());
            } else if !value.is_null() {
                candidates.push(value.clone());
            }
        }
    }
    for member in &team {
        let role = field(
            &[member],
            &["role", "peran", "position", "jabatan", "type", "role_name"],
        )
        .to_lowercase();
        if role.contains("asisten") || role.contains("assistant") || role.contains("co. asst") {
            candidates.push(member.clone());
        }
    }
    if candidates.is_empty() && !dpjp.is_null() {
        candidates.extend(team.iter().cloned());
    }
    for member in &candidates {
        let ids = assistant_ids(member, &team, unit);
        let dpjp_ids = person_ids(&dpjp);
        if (!dpjp_ids.is_empty() && ids.iter().any(|id| dpjp_ids.contains(id)))
            || member == &dpjp
            || remote_assistants.contains(member)
        {
            continue;
        }
        remote_assistants.push(member.clone());
        if let Some(id) = staff_id(&ids, unit).await? {
            if Some(id) != doctor && !assistants.contains(&id) {
                assistants.push(id);
            }
        }
    }
    let mut mapped = serde_json::Map::new();
    for (column, keys, size) in [
        (
            "patient_citizen_id",
            &["citizen_id", "patient_citizen_id", "ktp"][..],
            50,
        ),
        ("patient_occupation", &["pekerjaan", "occupation"][..], 50),
        ("patient_phone", &["no_hp", "phone", "patient_phone"][..], 20),
        ("patient_address", &["alamat", "address", "patient_address"][..], 255),
        ("patient_status", &["status_pasien", "patient_status", "status"][..], 50),
        (
            "patient_blood_type",
            &["gol_darah", "golongan_darah", "blood_type"][..],
            20,
        ),
        ("remote_location", &["lokasi", "location"][..], 255),
        (
            "remote_diagnosis",
            &["diagnosa", "diagnosis", "diagnosis_utama", "medical_diagnosis"][..],
            usize::MAX,
        ),
        (
            "remote_past_medical_history",
            &["riwayat_penyakit_dahulu", "past_medical_history"][..],
            usize::MAX,
        ),
        (
            "remote_family_history",
            &["riwayat_penyakit_keluarga", "family_history"][..],
            usize::MAX,
        ),
        (
            "remote_allergy_history",
            &["riwayat_alergi", "allergy_history"][..],
            usize::MAX,
        ),
        (
            "remote_medication_history",
            &["riwayat_pengobatan", "medication_history"][..],
            usize::MAX,
        ),
        (
            "remote_general_condition",
            &["keadaan_umum", "general_condition", "kesadaran"][..],
            255,
        ),
        ("remote_gcs", &["gcs"][..], 100),
        ("remote_blood_pressure", &["tekanan_darah", "blood_pressure"][..], 100),
        ("remote_pulse", &["nadi", "pulse", "heart_rate"][..], 100),
        (
            "remote_respiratory_rate",
            &["respirasi", "respiratory_rate", "rr"][..],
            100,
        ),
        (
            "remote_temperature",
            &["suhu", "temperature", "body_temperature"][..],
            100,
        ),
        (
            "remote_oxygen_saturation",
            &["saturasi", "saturasi_o2", "oxygen_saturation", "spo2"][..],
            100,
        ),
        (
            "remote_operation_start_at",
            &["waktu_mulai", "operation_start", "started_at"][..],
            100,
        ),
        (
            "remote_operation_end_at",
            &["waktu_selesai", "operation_end", "finished_at", "ended_at"][..],
            100,
        ),
        (
            "remote_operation_result",
            &["hasil_operasi", "operation_result", "result"][..],
            usize::MAX,
        ),
        (
            "remote_anesthesia_type",
            &["jenis_anestesi", "anesthesia_type", "anesthetic_type"][..],
            255,
        ),
        (
            "remote_anesthesia_officer",
            &["petugas_anestesi", "anesthesia_officer"][..],
            255,
        ),
        (
            "remote_laboratory_result",
            &["lab", "hasil_laboratorium", "laboratory_result", "lab_result"][..],
            usize::MAX,
        ),
        (
            "remote_radiology_result",
            &["radiologi", "hasil_radiologi", "radiology_result", "xray_result"][..],
            usize::MAX,
        ),
        (
            "remote_postop_advice",
            &["saran_anjuran", "saran_dokter", "doctor_advice", "postoperative_advice"][..],
            usize::MAX,
        ),
        (
            "remote_aldrete",
            &["aldrete", "aldrete_score", "skor_aldrete"][..],
            usize::MAX,
        ),
    ] {
        mapped.insert(column.into(), json!(limited(field(&sources, keys), size)));
    }
    for (column, keys) in [
        (
            "remote_operation_steps",
            &[
                "langkah_tindakan",
                "langkah_langkah_tindakan",
                "operation_steps",
                "steps",
            ][..],
        ),
        (
            "remote_preop_medications",
            &[
                "pra_operasi",
                "obat_pra_operasi",
                "preoperative_medications",
                "preop_medications",
            ][..],
        ),
        (
            "remote_postop_medications",
            &[
                "pasca_operasi",
                "obat_pasca_operasi",
                "postoperative_medications",
                "postop_medications",
            ][..],
        ),
    ] {
        mapped.insert(column.into(), json!(clinical_list(&sources, keys)));
    }
    mapped.insert("remote_anamnesis".into(), json!(anamnesis_text(&sources)));
    mapped.insert("remote_aldrete".into(), json!(aldrete_text(&anesthesia)));
    if mapped["remote_anesthesia_officer"].is_null() {
        mapped.insert(
            "remote_anesthesia_officer".into(),
            json!(limited(text(&team_details["anestesi"]), 255)),
        );
    }
    mapped.insert(
        "remote_supporting_medications".into(),
        json!(list_text(&details["obat_obatan"])),
    );
    mapped.insert("remote_operation_name".into(), json!(limited(procedure.clone(), 500)));
    let report = clinical_report(&mapped);
    let payload = serde_json::to_string(record).unwrap_or_default();
    let assistant = assistants.first().copied();
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .naive_utc()
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    for (key, value) in [
        ("source_provider", json!("medical_center")),
        ("source_hospital", json!(unit.to_lowercase())),
        ("remote_record_id", json!(id)),
        (
            "remote_record_url",
            json!(format!("https://medicalcenterime.my.id/staff/operations/{id}")),
        ),
        ("remote_event_at", json!(event)),
        ("remote_created_at", json!(created)),
        ("remote_updated_at", json!(updated)),
        ("remote_sync_state", json!("synced")),
        ("remote_last_pulled_at", json!(now)),
        ("remote_payload_json", json!(payload)),
        ("remote_medical_details_json", json!(details.to_string())),
        ("remote_team_json", json!(json!(team).to_string())),
        ("remote_dpjp_json", json!(dpjp.to_string())),
        (
            "remote_assistants_json",
            json!(serde_json::to_string(&remote_assistants).unwrap_or_default()),
        ),
        ("remote_photos_json", json!(record["photos"].to_string())),
        ("record_code", json!(code)),
        ("remote_record_number", json!(number)),
        ("patient_name", json!(name)),
        ("patient_dob", json!(dob)),
        ("patient_gender", json!(gender)),
        ("remote_operation_name", json!(limited(procedure.clone(), 500))),
        ("jenis_operasi", json!(limited(procedure, 255))),
        ("operasi_type", json!(if major { "major" } else { "minor" })),
        ("medical_result_html", json!(report)),
        ("doctor_id", json!(doctor)),
        ("assistant_id", json!(assistant)),
        ("created_by", json!(creator)),
        ("created_at", json!(event)),
        ("updated_at", json!(now)),
    ] {
        mapped.insert(key.into(), value);
    }
    let payload = Value::Object(mapped).to_string();
    let source_json = record.to_string();
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext('medical-center:' || {unit} || ':' || {id}))").statement().await?;
        if db::query!(tx, "SELECT l.medical_record_id FROM ems2_medical_center_mirror_links l JOIN medical_records r ON r.id=l.medical_record_id WHERE l.hospital_code={unit} AND l.remote_record_id={id} AND r.source_provider='ems2' AND r.source_hospital=l.hospital_code AND r.remote_record_id=l.source_medical_record_id::text AND r.record_code=l.source_record_code AND r.visibility_scope='standard'")
            .select_one().await?.is_some()
        {
            return Ok(true);
        }
        if insert_only && db::query!(tx, "SELECT id FROM medical_records WHERE source_provider='medical_center' AND source_hospital={unit} AND remote_record_id={id}")
            .select_one().await?.is_some()
        {
            return Ok(false);
        }
        let newer = db::query!(tx, "SELECT id FROM medical_records
            WHERE source_provider='medical_center' AND source_hospital={unit} AND remote_record_id={id}
            AND remote_updated_at IS NOT NULL
            AND (CAST({updated} AS timestamp) IS NULL OR remote_updated_at > CAST({updated} AS timestamp))")
            .select_one().await?.is_some();
        if newer {
            return Ok(false);
        }
        let unchanged = db::query!(tx, r#"UPDATE medical_records
            SET remote_sync_state='synced',remote_last_pulled_at=CURRENT_TIMESTAMP,remote_last_error=NULL,
                assistant_id=coalesce(assistant_id,{assistant}::integer)
            WHERE source_provider='medical_center' AND source_hospital={unit} AND remote_record_id={id}
            AND remote_payload_json::jsonb={source_json}::jsonb AND medical_result_html IS NOT DISTINCT FROM {report} RETURNING id"#).select_one().await?;
        let mirror_id: i32 = if let Some(row) = unchanged {
            row.try_get("id")?
        } else {
        let conflict: bool = db::query!(tx, r#"SELECT EXISTS(SELECT 1 FROM medical_records WHERE record_code={code}
            AND NOT (coalesce(source_provider,'')='medical_center' AND coalesce(source_hospital,'')={unit} AND coalesce(remote_record_id,'')={id})) AS conflict"#)
            .select_one().await?.unwrap().try_get("conflict")?;
        if conflict { return Ok(false); }
        let mirror = db::query!(tx, r#"INSERT INTO medical_records (patient_citizen_id, patient_occupation, patient_phone, patient_address, patient_status, patient_blood_type, remote_location, remote_operation_name, remote_diagnosis, remote_anamnesis, remote_past_medical_history, remote_family_history, remote_allergy_history, remote_medication_history, remote_general_condition, remote_gcs, remote_blood_pressure, remote_pulse, remote_respiratory_rate, remote_temperature, remote_oxygen_saturation, remote_operation_start_at, remote_operation_end_at, remote_operation_steps, remote_operation_result, remote_anesthesia_type, remote_anesthesia_officer, remote_preop_medications, remote_postop_medications, remote_laboratory_result, remote_radiology_result, remote_postop_advice, remote_aldrete, source_provider, source_hospital, remote_record_id, remote_record_url, remote_event_at, remote_created_at, remote_updated_at, remote_sync_state, remote_last_pulled_at, remote_payload_json, remote_medical_details_json, remote_team_json, remote_dpjp_json, remote_assistants_json, remote_photos_json, record_code, remote_record_number, patient_name, patient_dob, patient_gender, jenis_operasi, operasi_type, medical_result_html, doctor_id, assistant_id, created_by, created_at, updated_at)
 SELECT x.patient_citizen_id, x.patient_occupation, x.patient_phone, x.patient_address, x.patient_status, x.patient_blood_type, x.remote_location, x.remote_operation_name, x.remote_diagnosis, x.remote_anamnesis, x.remote_past_medical_history, x.remote_family_history, x.remote_allergy_history, x.remote_medication_history, x.remote_general_condition, x.remote_gcs, x.remote_blood_pressure, x.remote_pulse, x.remote_respiratory_rate, x.remote_temperature, x.remote_oxygen_saturation, x.remote_operation_start_at, x.remote_operation_end_at, x.remote_operation_steps, x.remote_operation_result, x.remote_anesthesia_type, x.remote_anesthesia_officer, x.remote_preop_medications, x.remote_postop_medications, x.remote_laboratory_result, x.remote_radiology_result, x.remote_postop_advice, x.remote_aldrete, x.source_provider, x.source_hospital, x.remote_record_id, x.remote_record_url, x.remote_event_at, x.remote_created_at, x.remote_updated_at, x.remote_sync_state, x.remote_last_pulled_at, x.remote_payload_json, x.remote_medical_details_json, x.remote_team_json, x.remote_dpjp_json, x.remote_assistants_json, x.remote_photos_json, x.record_code, x.remote_record_number, x.patient_name, x.patient_dob, x.patient_gender, x.jenis_operasi, x.operasi_type, x.medical_result_html, x.doctor_id, x.assistant_id, x.created_by, x.created_at, x.updated_at
 FROM jsonb_populate_record(NULL::medical_records, {payload}::jsonb) x
 ON CONFLICT (source_provider,source_hospital,remote_record_id) DO UPDATE SET patient_citizen_id=excluded.patient_citizen_id, patient_occupation=excluded.patient_occupation, patient_phone=excluded.patient_phone, patient_address=excluded.patient_address, patient_status=excluded.patient_status, patient_blood_type=excluded.patient_blood_type, remote_location=excluded.remote_location, remote_operation_name=excluded.remote_operation_name, remote_diagnosis=excluded.remote_diagnosis, remote_anamnesis=excluded.remote_anamnesis, remote_past_medical_history=excluded.remote_past_medical_history, remote_family_history=excluded.remote_family_history, remote_allergy_history=excluded.remote_allergy_history, remote_medication_history=excluded.remote_medication_history, remote_general_condition=excluded.remote_general_condition, remote_gcs=excluded.remote_gcs, remote_blood_pressure=excluded.remote_blood_pressure, remote_pulse=excluded.remote_pulse, remote_respiratory_rate=excluded.remote_respiratory_rate, remote_temperature=excluded.remote_temperature, remote_oxygen_saturation=excluded.remote_oxygen_saturation, remote_operation_start_at=excluded.remote_operation_start_at, remote_operation_end_at=excluded.remote_operation_end_at, remote_operation_steps=excluded.remote_operation_steps, remote_operation_result=excluded.remote_operation_result, remote_anesthesia_type=excluded.remote_anesthesia_type, remote_anesthesia_officer=excluded.remote_anesthesia_officer, remote_preop_medications=excluded.remote_preop_medications, remote_postop_medications=excluded.remote_postop_medications, remote_laboratory_result=excluded.remote_laboratory_result, remote_radiology_result=excluded.remote_radiology_result, remote_postop_advice=excluded.remote_postop_advice, remote_aldrete=excluded.remote_aldrete, remote_record_url=excluded.remote_record_url, remote_event_at=excluded.remote_event_at, remote_created_at=excluded.remote_created_at, remote_updated_at=excluded.remote_updated_at, remote_sync_state=excluded.remote_sync_state, remote_last_pulled_at=excluded.remote_last_pulled_at, remote_payload_json=excluded.remote_payload_json, remote_medical_details_json=excluded.remote_medical_details_json, remote_team_json=excluded.remote_team_json, remote_dpjp_json=excluded.remote_dpjp_json, remote_assistants_json=excluded.remote_assistants_json, remote_photos_json=excluded.remote_photos_json, record_code=excluded.record_code, remote_record_number=excluded.remote_record_number, patient_name=excluded.patient_name, patient_dob=excluded.patient_dob, patient_gender=excluded.patient_gender, jenis_operasi=excluded.jenis_operasi, operasi_type=excluded.operasi_type, medical_result_html=excluded.medical_result_html, doctor_id=excluded.doctor_id, assistant_id=excluded.assistant_id, created_by=excluded.created_by, updated_at=excluded.updated_at RETURNING id"#).select_one().await?;
        let Some(mirror) = mirror else { return Ok(false); };
        let mirror_id: i32 = mirror.try_get("id")?;
        db::query!(tx,"DELETE FROM medical_record_assistants WHERE medical_record_id={mirror_id} AND NOT ems2_verified").statement().await?;
            mirror_id
        };
        for (index, assistant) in assistants.iter().enumerate() {
            let order = (index + 1) as i32;
            db::query!(tx,"INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id,sort_order) SELECT {mirror_id},{assistant},{order} WHERE NOT EXISTS (SELECT 1 FROM medical_record_assistants WHERE medical_record_id={mirror_id} AND assistant_user_id={assistant})").statement().await?;
        }
        super::medical_reductions::create_for_record(tx, mirror_id).await?;
        Ok(true)
    }).await
}
