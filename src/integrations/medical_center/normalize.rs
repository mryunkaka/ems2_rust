use serde_json::{Map, Value};

/// The PHI-bearing normalized values used by the mirror writer. Keep this type
/// internal to the server and never attach it to logs, errors, or UI props.
#[derive(Clone)]
pub struct NormalizedRecord {
    pub remote_id: String,
    pub patient_name: String,
    pub patient_gender: Option<String>,
    pub operation_name: String,
    pub operation_type: String,
    pub medical_details: Value,
    pub remote_team: Value,
    pub remote_dpjp: Value,
    pub remote_assistants: Value,
    pub remote_payload: Value,
}

pub fn normalize_record(record: &Value) -> NormalizedRecord {
    let details = object_or_json(record.get("medical_details"));
    let patient = first_object(&[
        details.get("pasien"),
        details.get("patient"),
        record.get("pasien"),
        record.get("patient"),
    ]);
    let operation = first_object(&[
        details.get("tindakan"),
        details.get("operasi"),
        details.get("operation"),
        record.get("tindakan"),
        record.get("operation"),
    ]);
    let details_value = Value::Object(details.clone());
    let patient_value = Value::Object(patient.clone());
    let operation_value = Value::Object(operation.clone());
    let team_value =
        first_present(&[record.get("members"), details.get("tim"), details.get("members")]).unwrap_or(&Value::Null);
    let team = team_value.as_array().cloned().unwrap_or_default();
    let mut dpjp = first_present(&[
        record.get("dpjp"),
        details.get("dpjp"),
        record.get("dokter_dpjp"),
        details.get("dokter_dpjp"),
        record.get("doctor_dpjp"),
        details.get("doctor_dpjp"),
        record.get("dokter"),
        details.get("dokter"),
        record.get("doctor"),
        details.get("doctor"),
        record.get("dpjp_name"),
        details.get("dpjp_name"),
    ])
    .cloned()
    .unwrap_or(Value::Null);
    let mut assistants = Map::new();

    if let Some(team_details) = details.get("tim").and_then(Value::as_object) {
        for key in ["asisten_1", "asisten_2", "asisten_3", "asisten_4", "asisten_5"] {
            if let Some(value) = nonempty(team_details.get(key)) {
                assistants.insert(key.to_owned(), value.clone());
            }
        }
    }
    for (index, member) in team.iter().enumerate() {
        let role = text(first_present(&[
            member.get("role"),
            member.get("peran"),
            member.get("position"),
            member.get("jabatan"),
            member.get("type"),
            member.get("role_name"),
        ]));
        let role_lower = role.to_lowercase();
        if role_lower.contains("asisten") || role_lower.contains("assistant") || role_lower.contains("co-ass") {
            assistants.insert(format!("member_{index}"), member.clone());
        } else if is_empty(&dpjp) && (role_lower.contains("dpjp") || role_lower.contains("penanggung jawab")) {
            dpjp = member.clone();
        }
    }

    // Some older API responses omit `dpjp` but identify the creator as the
    // DPJP through the score and matching remote staff identifiers.
    if is_empty(&dpjp)
        && number_at(record, &["poin", "dpjp"]) > 0.0
        && let Some(creator) = record.get("creator")
    {
        let creator_person = person(creator);
        for member in &team {
            if same_person(&creator_person, &person(member)) {
                dpjp = creator.clone();
                break;
            }
        }
    }

    if !is_empty(&dpjp) && assistants.is_empty() {
        let dpjp_person = person(&dpjp);
        for (index, member) in team.iter().enumerate() {
            let member_person = person(member);
            if same_person(&dpjp_person, &member_person)
                || (dpjp_person.name.eq_ignore_ascii_case(&member_person.name) && !dpjp_person.name.is_empty())
            {
                continue;
            }
            assistants.insert(format!("member_{index}"), member.clone());
        }
    }

    let name = first_path_text(
        &[record, &details_value, &patient_value],
        &["nama_pasien", "patient_name", "name", "full_name"],
    );
    let operation_name = first_path_text(
        &[record, &details_value, &operation_value],
        &["tindakan_operasi", "nama_tindakan", "operation_name", "procedure_name"],
    );
    let operation_kind = first_path_text(
        &[record, &details_value, &operation_value],
        &["jenis_operasi", "operasi_type", "operation_type", "operation_level"],
    );
    let gender_raw = first_path_text(
        &[record, &details_value, &patient_value],
        &[
            "jenis_kelamin",
            "gender",
            "patient_gender",
            "sex",
            "jenis_kelamin_pasien",
        ],
    );

    let assistants = assistants
        .into_iter()
        .map(|(key, value)| {
            let parsed = person(&value);
            let mut normalized = value.as_object().cloned().unwrap_or_default();
            normalized.insert("remote_name".to_owned(), Value::String(parsed.name));
            normalized.insert("remote_citizen_id".to_owned(), Value::String(parsed.citizen_id));
            normalized.insert("remote_staff_id".to_owned(), Value::String(parsed.staff_id));
            normalized.insert("local_id".to_owned(), Value::Null);
            normalized.insert("local_name".to_owned(), Value::String(String::new()));
            normalized.insert("unmapped".to_owned(), Value::Bool(true));
            (key, Value::Object(normalized))
        })
        .collect();

    NormalizedRecord {
        remote_id: text(record.get("id")),
        patient_name: if name.is_empty() { "-".to_owned() } else { name },
        patient_gender: normalize_gender(&gender_raw),
        operation_type: normalize_operation_type(&operation_kind, &operation_name),
        operation_name,
        medical_details: Value::Object(details),
        remote_team: Value::Array(team),
        remote_dpjp: normalize_person_value(&dpjp),
        remote_assistants: Value::Object(assistants),
        remote_payload: record.clone(),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Person {
    name: String,
    citizen_id: String,
    staff_id: String,
    remote_id: Value,
}

fn person(value: &Value) -> Person {
    let nested = first_present(&[value.get("user"), value.get("staff")]);
    let name = first_path_text(
        &[value, nested.unwrap_or(&Value::Null)],
        &["name", "full_name", "nama", "staff_name", "nama_staff", "remote_name"],
    );
    let mut citizen_id = text(value.get("citizen_id"));
    let mut staff_id = first_path_text(&[value], &["staff_id", "kode_medis"]);
    if let Some(nested) = nested {
        if citizen_id.is_empty() {
            citizen_id = text(nested.get("citizen_id"));
        }
        if staff_id.is_empty() {
            staff_id = first_path_text(&[nested], &["staff_id", "kode_medis"]);
        }
    }
    Person {
        name,
        citizen_id,
        staff_id,
        remote_id: value.get("id").cloned().unwrap_or(Value::Null),
    }
}

fn normalize_person_value(value: &Value) -> Value {
    if value.is_object() {
        let mut map = value.as_object().cloned().unwrap_or_default();
        let parsed = person(value);
        map.insert("name".to_owned(), Value::String(parsed.name));
        map.insert("citizen_id".to_owned(), Value::String(parsed.citizen_id));
        map.insert("staff_id".to_owned(), Value::String(parsed.staff_id));
        map.insert("remote_id".to_owned(), parsed.remote_id);
        Value::Object(map)
    } else if value.is_null() {
        Value::Object(Map::new())
    } else {
        let raw = text(Some(value));
        let (name, citizen_id) = raw
            .rsplit_once('(')
            .filter(|(_, tail)| tail.ends_with(')'))
            .map(|(name, tail)| (name.trim().to_owned(), tail.trim_end_matches(')').trim().to_owned()))
            .unwrap_or((raw, String::new()));
        serde_json::json!({"name": name, "citizen_id": citizen_id, "staff_id": "", "remote_id": null})
    }
}

fn same_person(left: &Person, right: &Person) -> bool {
    (!left.remote_id.is_null() && left.remote_id == right.remote_id)
        || (!left.staff_id.is_empty() && left.staff_id == right.staff_id)
        || (!left.citizen_id.is_empty() && left.citizen_id == right.citizen_id)
}

fn normalize_gender(value: &str) -> Option<String> {
    let normalized = value.to_lowercase().replace(['-', '_', ' '], "");
    match normalized.as_str() {
        "lakilaki" | "male" | "pria" | "l" => Some("Laki-laki".to_owned()),
        "perempuan" | "female" | "wanita" | "p" => Some("Perempuan".to_owned()),
        _ => None,
    }
}

fn normalize_operation_type(kind: &str, name: &str) -> String {
    let text = format!("{} {}", kind, name).to_lowercase();
    if ["minor", "kecil", "ringan"].iter().any(|key| text.contains(key)) {
        return "minor".to_owned();
    }
    if [
        "major",
        "mayor",
        "besar",
        "orif",
        "laparotomi",
        "laparotomy",
        "kraniotomi",
        "craniotomy",
    ]
    .iter()
    .any(|key| text.contains(key))
    {
        return "major".to_owned();
    }
    "minor".to_owned()
}

fn object_or_json(value: Option<&Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(map)) => map.clone(),
        Some(Value::String(encoded)) => serde_json::from_str::<Value>(encoded)
            .ok()
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default(),
        _ => Map::new(),
    }
}

fn first_object(values: &[Option<&Value>]) -> Map<String, Value> {
    values
        .iter()
        .filter_map(|value| value.map(|value| object_or_json(Some(value))))
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn first_present<'a>(values: &[Option<&'a Value>]) -> Option<&'a Value> {
    values
        .iter()
        .filter_map(|value| *value)
        .find(|value| nonempty(Some(value)).is_some())
}

fn nonempty(value: Option<&Value>) -> Option<&Value> {
    value.filter(|value| !value.is_null() && *value != "")
}

fn is_empty(value: &Value) -> bool {
    value.is_null() || *value == ""
}

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.trim().to_owned(),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::Bool(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn first_path_text(sources: &[&Value], keys: &[&str]) -> String {
    for source in sources {
        for key in keys {
            let value = key.split('.').try_fold(*source, |value, part| value.get(part));
            let value = text(value);
            if !value.is_empty() {
                return value;
            }
        }
    }
    String::new()
}

fn number_at(value: &Value, path: &[&str]) -> f64 {
    path.iter()
        .try_fold(value, |value, part| value.get(*part))
        .and_then(Value::as_f64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::normalize_record;
    use serde_json::json;

    #[test]
    fn maps_nested_patient_and_operation_data_and_team_roles() {
        let mapped = normalize_record(&json!({
            "id": 436,
            "hospital": "roxwood",
            "nama_pasien": "Synthetic Patient",
            "members": [
                {"role":"Dokter DPJP", "user":{"full_name":"dr. Synthetic Doctor", "staff_id":"D-1"}},
                {"role":"Asisten Operasi", "user":{"full_name":"Synthetic Assistant", "staff_id":"A-1"}}
            ],
            "medical_details": {
                "pasien":{"jenis_kelamin":"Laki-Laki"},
                "tindakan":{"nama_tindakan":"Operasi Uji"}
            }
        }));
        assert_eq!(mapped.patient_gender.as_deref(), Some("Laki-laki"));
        assert_eq!(mapped.operation_name, "Operasi Uji");
        assert_eq!(mapped.remote_dpjp["name"], "dr. Synthetic Doctor");
        assert_eq!(
            mapped.remote_assistants["member_1"]["remote_name"],
            "Synthetic Assistant"
        );
        assert_eq!(mapped.remote_assistants["member_1"]["remote_staff_id"], "A-1");
    }

    #[test]
    fn infers_legacy_dpjp_from_creator_score_and_assistant_from_team() {
        let mapped = normalize_record(&json!({
            "id": 437,
            "poin":{"dpjp":80},
            "creator":{"id":12,"name":"Synthetic Doctor","staff_id":"DOC-12"},
            "members":[
                {"id":12,"name":"Synthetic Doctor","staff_id":"DOC-12"},
                {"id":13,"name":"Synthetic Assistant","staff_id":"AST-13"}
            ]
        }));
        assert_eq!(mapped.remote_dpjp["staff_id"], "DOC-12");
        assert_eq!(
            mapped.remote_assistants["member_1"]["remote_name"],
            "Synthetic Assistant"
        );
    }
}
