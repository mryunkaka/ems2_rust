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
    pub columns: Map<String, Value>,
    pub medical_details: Value,
    pub remote_team: Value,
    pub remote_dpjp: Value,
    pub remote_assistants: Value,
    pub remote_payload: Value,
    pub remote_creator: Value,
    pub remote_first_responder: Value,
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
    let team_details = object_or_json(details.get("tim"));
    let team_details_value = Value::Object(team_details.clone());
    let details_value = Value::Object(details.clone());
    let patient_value = Value::Object(patient.clone());
    let operation_value = Value::Object(operation.clone());
    let anesthesia = object_or_json(first_present(&[details.get("anestesi"), details.get("anesthesia")]));
    let vitals = object_or_json(first_present(&[
        details.get("ttv"),
        details.get("tanda_vital"),
        details.get("vital_signs"),
    ]));
    let history = object_or_json(first_present(&[
        details.get("anamnesis"),
        details.get("riwayat"),
        details.get("history"),
    ]));
    let supporting = object_or_json(first_present(&[details.get("penunjang"), details.get("supporting")]));
    let anesthesia_value = Value::Object(anesthesia.clone());
    let vitals_value = Value::Object(vitals.clone());
    let history_value = Value::Object(history.clone());
    let supporting_value = Value::Object(supporting.clone());
    let team_value =
        first_present(&[record.get("members"), details.get("tim"), details.get("members")]).unwrap_or(&Value::Null);
    let team = values_as_array(team_value);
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
        team_details.get("dokter_dpjp"),
        team_details.get("doctor_dpjp"),
        team_details.get("dokter"),
        team_details.get("doctor"),
        team_details.get("dpjp_name"),
    ])
    .cloned()
    .unwrap_or(Value::Null);
    let mut assistants = Map::new();

    for key in ["asisten_1", "asisten_2", "asisten_3", "asisten_4", "asisten_5"] {
        if let Some(value) = nonempty(team_details.get(key)) {
            assistants.insert(key.to_owned(), value.clone());
        }
    }
    let details_object = Value::Object(details.clone());
    for source in [record, &details_object, &team_details_value] {
        for key in ["assistants", "asisten", "assistant"] {
            let Some(value) = source.get(key).filter(|value| !value.is_null() && *value != "") else {
                continue;
            };
            if let Some(items) = value.as_array() {
                for (index, item) in items.iter().enumerate() {
                    assistants.insert(format!("{key}_{index}"), item.clone());
                }
            } else {
                assistants.insert(format!("{key}_0"), value.clone());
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

    let sources = [
        record,
        &details_value,
        &patient_value,
        &operation_value,
        &anesthesia_value,
        &vitals_value,
        &history_value,
        &supporting_value,
        &team_details_value,
    ];
    let fields = normalize_columns(NormalizationParts {
        record,
        details: &details_value,
        team: &team,
        anesthesia: &anesthesia,
        sources: &sources,
        operation_name: &operation_name,
        operation_kind: &operation_kind,
        gender_raw: &gender_raw,
        dpjp: &dpjp,
        assistants: &assistants,
    });
    let remote_creator = first_present(&[
        record.get("creator"),
        record.get("created_by"),
        record.get("created_by_name"),
        record.get("input_by"),
        record.get("input_by_name"),
        record.get("diinput_oleh"),
        record.get("entered_by"),
        record.get("author"),
        details.get("creator"),
        details.get("created_by"),
        details.get("created_by_name"),
        details.get("input_by"),
        details.get("input_by_name"),
        details.get("diinput_oleh"),
        details.get("entered_by"),
        details.get("author"),
    ])
    .cloned()
    .unwrap_or(Value::Null);
    let remote_first_responder = team_details.get("first_responder").cloned().unwrap_or(Value::Null);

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
        columns: fields,
        medical_details: Value::Object(details),
        remote_team: Value::Array(team),
        remote_dpjp: normalize_person_value(&dpjp),
        remote_assistants: Value::Object(assistants),
        remote_payload: record.clone(),
        remote_creator,
        remote_first_responder,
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
    let mut citizen_id = first_path_text(&[value], &["citizen_id", "remote_citizen_id"]);
    let mut staff_id = first_path_text(&[value], &["staff_id", "kode_medis", "remote_staff_id"]);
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

pub(super) fn person_identifiers(value: &Value) -> (String, String, String) {
    let person = person(value);
    (person.name, person.citizen_id, person.staff_id)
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

fn insert_field(fields: &mut Map<String, Value>, key: &str, value: Value) {
    fields.insert(key.to_owned(), value);
}

struct NormalizationParts<'a> {
    record: &'a Value,
    details: &'a Value,
    team: &'a [Value],
    anesthesia: &'a Map<String, Value>,
    sources: &'a [&'a Value],
    operation_name: &'a str,
    operation_kind: &'a str,
    gender_raw: &'a str,
    dpjp: &'a Value,
    assistants: &'a Map<String, Value>,
}

fn normalize_columns(parts: NormalizationParts<'_>) -> Map<String, Value> {
    let NormalizationParts {
        record,
        details,
        team,
        anesthesia,
        sources,
        operation_name,
        operation_kind,
        gender_raw,
        dpjp,
        assistants,
    } = parts;
    let get = |aliases: &[&str]| first_value(sources, aliases);
    let remote_id = text(record.get("id"));
    let event_at = datetime_for_db(record.get("tanggal_waktu"));
    let event_day = event_at
        .as_deref()
        .and_then(|value| value.get(..10))
        .map(|date| date.replace('-', ""))
        .unwrap_or_else(today_jakarta_compact);
    let record_number = get(&[
        "no_rekam_medis",
        "nomor_rekam_medis",
        "medical_record_no",
        "record_number",
        "medical_record_number",
        "record_code",
        "no_rm",
    ]);
    let record_code = if record_number.is_empty() {
        format!("MR-{event_day}-{remote_id}")
    } else {
        record_number.clone()
    };
    let gender = normalize_gender(gender_raw);
    let patient_name = get(&["nama_pasien", "patient_name"]);
    let patient_name = if patient_name.is_empty() {
        "-".to_owned()
    } else {
        patient_name
    };
    let mut fields = Map::new();
    let put_text = |fields: &mut Map<String, Value>, key: &str, aliases: &[&str]| {
        fields.insert(key.to_owned(), Value::String(get(aliases)));
    };

    insert_field(
        &mut fields,
        "source_provider",
        Value::String("medical_center".to_owned()),
    );
    insert_field(&mut fields, "source_hospital", Value::String("roxwood".to_owned()));
    insert_field(&mut fields, "remote_record_id", Value::String(remote_id.clone()));
    insert_field(
        &mut fields,
        "remote_record_url",
        Value::String(super::remote_detail_url(&remote_id).unwrap_or_default()),
    );
    insert_field(&mut fields, "remote_record_number", Value::String(record_number));
    insert_field(&mut fields, "record_code", Value::String(record_code));
    insert_field(&mut fields, "patient_name", Value::String(patient_name));
    insert_field(
        &mut fields,
        "patient_citizen_id",
        Value::String(get(&["citizen_id", "patient_citizen_id", "ktp", "patient.citizen_id"])),
    );
    insert_field(
        &mut fields,
        "patient_dob",
        date_for_db(&get(&["dob", "patient_dob", "tanggal_lahir"])),
    );
    insert_field(
        &mut fields,
        "patient_gender",
        gender.map(Value::String).unwrap_or(Value::Null),
    );
    put_text(
        &mut fields,
        "patient_blood_type",
        &["gol_darah", "golongan_darah", "blood_type", "patient.blood_type"],
    );
    put_text(
        &mut fields,
        "patient_occupation",
        &["pekerjaan", "occupation", "patient.occupation"],
    );
    put_text(
        &mut fields,
        "patient_phone",
        &["no_hp", "phone", "patient_phone", "patient.phone"],
    );
    put_text(
        &mut fields,
        "patient_address",
        &["alamat", "address", "patient_address", "patient.address"],
    );
    put_text(
        &mut fields,
        "patient_status",
        &["status_pasien", "patient_status", "status"],
    );
    put_text(&mut fields, "remote_location", &["lokasi", "location"]);
    put_text(
        &mut fields,
        "remote_diagnosis",
        &["diagnosa", "diagnosis", "diagnosis_utama", "medical_diagnosis"],
    );
    let anamnesis = first_raw(
        sources,
        &[
            "anamnesis_keluhan",
            "anamnesis",
            "keluhan_utama",
            "complaint",
            "chief_complaint",
        ],
    )
    .map(value_to_text)
    .unwrap_or_default();
    insert_field(&mut fields, "remote_anamnesis", Value::String(anamnesis));
    put_text(
        &mut fields,
        "remote_past_medical_history",
        &["riwayat_penyakit_dahulu", "past_medical_history"],
    );
    put_text(
        &mut fields,
        "remote_family_history",
        &["riwayat_penyakit_keluarga", "family_history"],
    );
    put_text(
        &mut fields,
        "remote_allergy_history",
        &["riwayat_alergi", "allergy_history"],
    );
    put_text(
        &mut fields,
        "remote_medication_history",
        &["riwayat_pengobatan", "medication_history"],
    );
    put_text(
        &mut fields,
        "remote_general_condition",
        &["keadaan_umum", "general_condition", "kesadaran", "consciousness"],
    );
    put_text(&mut fields, "remote_gcs", &["gcs"]);
    put_text(
        &mut fields,
        "remote_blood_pressure",
        &["tekanan_darah", "blood_pressure", "vitals.blood_pressure"],
    );
    put_text(
        &mut fields,
        "remote_pulse",
        &["nadi", "pulse", "heart_rate", "vitals.pulse"],
    );
    put_text(
        &mut fields,
        "remote_respiratory_rate",
        &["respirasi", "respiratory_rate", "rr", "vitals.respiratory_rate"],
    );
    put_text(
        &mut fields,
        "remote_temperature",
        &["suhu", "temperature", "body_temperature", "vitals.temperature"],
    );
    put_text(
        &mut fields,
        "remote_oxygen_saturation",
        &[
            "saturasi",
            "saturasi_o2",
            "oxygen_saturation",
            "spo2",
            "vitals.oxygen_saturation",
        ],
    );
    insert_field(
        &mut fields,
        "remote_operation_name",
        Value::String(operation_name.to_owned()),
    );
    put_text(
        &mut fields,
        "remote_operation_start_at",
        &["waktu_mulai", "operation_start", "started_at"],
    );
    put_text(
        &mut fields,
        "remote_operation_end_at",
        &["waktu_selesai", "operation_end", "finished_at"],
    );
    insert_field(
        &mut fields,
        "remote_operation_steps",
        Value::String(get(&[
            "langkah_tindakan",
            "langkah_langkah_tindakan",
            "operation_steps",
            "steps",
        ])),
    );
    put_text(
        &mut fields,
        "remote_operation_result",
        &["hasil_operasi", "operation_result", "result"],
    );
    put_text(
        &mut fields,
        "remote_anesthesia_type",
        &["jenis_anestesi", "anesthesia_type", "anesthetic_type"],
    );
    let anesthesia_officer = get(&["petugas_anestesi", "anesthesia_officer"]);
    let anesthesia_officer = if anesthesia_officer.is_empty() {
        text(anesthesia.get("anestesi"))
    } else {
        anesthesia_officer
    };
    insert_field(
        &mut fields,
        "remote_anesthesia_officer",
        Value::String(anesthesia_officer),
    );
    insert_field(
        &mut fields,
        "remote_preop_medications",
        Value::String(get(&[
            "pra_operasi",
            "obat_pra_operasi",
            "preoperative_medications",
            "preop_medications",
        ])),
    );
    insert_field(
        &mut fields,
        "remote_postop_medications",
        Value::String(get(&[
            "pasca_operasi",
            "obat_pasca_operasi",
            "postoperative_medications",
            "postop_medications",
        ])),
    );
    put_text(
        &mut fields,
        "remote_laboratory_result",
        &["lab", "hasil_laboratorium", "laboratory_result", "lab_result"],
    );
    put_text(
        &mut fields,
        "remote_radiology_result",
        &["radiologi", "hasil_radiologi", "radiology_result", "xray_result"],
    );
    put_text(
        &mut fields,
        "remote_postop_advice",
        &["saran_anjuran", "saran_dokter", "doctor_advice", "postoperative_advice"],
    );
    let details = details.as_object().cloned().unwrap_or_default();
    insert_field(
        &mut fields,
        "remote_supporting_medications",
        Value::String(list_text(details.get("obat_obatan").unwrap_or(&Value::Null))),
    );
    insert_field(&mut fields, "remote_aldrete", Value::String(aldrete_text(anesthesia)));
    insert_field(&mut fields, "remote_team_json", json_or_null(&resolved_team(team)));
    insert_field(&mut fields, "remote_dpjp_json", normalize_person_value(dpjp));
    insert_field(
        &mut fields,
        "remote_assistants_json",
        Value::Object(resolved_assistants(assistants)),
    );
    insert_field(
        &mut fields,
        "remote_photos_json",
        first_present(&[record.get("photos"), details.get("photos")])
            .cloned()
            .unwrap_or(Value::Array(Vec::new())),
    );
    insert_field(&mut fields, "remote_medical_details_json", Value::Object(details));
    insert_field(&mut fields, "remote_payload_json", record.clone());
    insert_field(
        &mut fields,
        "remote_event_at",
        event_at.clone().map(Value::String).unwrap_or(Value::Null),
    );
    insert_field(
        &mut fields,
        "remote_created_at",
        datetime_for_db(record.get("created_at"))
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    insert_field(
        &mut fields,
        "remote_updated_at",
        datetime_for_db(record.get("updated_at"))
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    insert_field(
        &mut fields,
        "remote_sync_state",
        Value::String(if event_at.is_some() { "synced" } else { "needs_review" }.to_owned()),
    );
    insert_field(
        &mut fields,
        "remote_last_error",
        if event_at.is_some() {
            Value::Null
        } else {
            Value::String("tanggal_waktu tidak valid atau kosong.".to_owned())
        },
    );
    let result_html = build_result_html(&fields);
    insert_field(&mut fields, "medical_result_html", Value::String(result_html));
    insert_field(
        &mut fields,
        "operasi_type",
        Value::String(normalize_operation_type(operation_kind, operation_name)),
    );
    insert_field(&mut fields, "jenis_operasi", Value::String(operation_name.to_owned()));
    insert_field(&mut fields, "doctor_id", Value::Null);
    insert_field(&mut fields, "assistant_id", Value::Null);
    insert_field(&mut fields, "created_by", Value::Null);
    fields
}

fn first_value(sources: &[&Value], aliases: &[&str]) -> String {
    for source in sources {
        for alias in aliases {
            let found = alias.split('.').try_fold(*source, |value, part| value.get(part));
            let value = if let Some(Value::Array(items)) = found {
                list_text(&Value::Array(items.clone()))
            } else {
                text(found)
            };
            if !value.is_empty() {
                return value;
            }
        }
    }
    String::new()
}

fn resolved_team(team: &[Value]) -> Value {
    Value::Array(
        team.iter()
            .map(|member| {
                let mut object = member.as_object().cloned().unwrap_or_else(|| {
                    let person = person(member);
                    serde_json::Map::from_iter([("remote_name".to_owned(), Value::String(person.name))])
                });
                object.insert("local_id".to_owned(), Value::Null);
                object.insert("local_name".to_owned(), Value::String(String::new()));
                object.insert("unmapped".to_owned(), Value::Bool(true));
                Value::Object(object)
            })
            .collect(),
    )
}

fn resolved_assistants(assistants: &Map<String, Value>) -> Map<String, Value> {
    assistants
        .iter()
        .map(|(key, assistant)| {
            let person = person(assistant);
            let mut object = assistant.as_object().cloned().unwrap_or_default();
            object.insert("remote_name".to_owned(), Value::String(person.name));
            object.insert("remote_citizen_id".to_owned(), Value::String(person.citizen_id));
            object.insert("remote_staff_id".to_owned(), Value::String(person.staff_id));
            object.insert("local_id".to_owned(), Value::Null);
            object.insert("local_name".to_owned(), Value::String(String::new()));
            object.insert("unmapped".to_owned(), Value::Bool(true));
            (key.clone(), Value::Object(object))
        })
        .collect()
}

fn json_or_null(value: &Value) -> Value {
    value.clone()
}

fn list_text(value: &Value) -> String {
    if let Some(array) = value.as_array() {
        let mut output = Vec::new();
        for item in array {
            let value = if item.is_array() {
                list_text(item)
            } else {
                text(Some(item))
            };
            if !value.is_empty() && !output.contains(&value) {
                output.push(value);
            }
        }
        output.join("\n")
    } else {
        text(Some(value))
    }
}

fn first_raw<'a>(sources: &[&'a Value], aliases: &[&str]) -> Option<&'a Value> {
    for source in sources {
        for alias in aliases {
            let value = alias.split('.').try_fold(*source, |value, part| value.get(part));
            if nonempty(value).is_some() {
                return value;
            }
        }
    }
    None
}

fn value_to_text(value: &Value) -> String {
    if let Some(object) = value.as_object() {
        return object
            .iter()
            .filter_map(|(key, item)| {
                let text = value_to_text(item);
                if text.is_empty() {
                    None
                } else {
                    let label = key
                        .replace(['_', '-'], " ")
                        .split_whitespace()
                        .map(|part| {
                            let mut chars = part.chars();
                            chars
                                .next()
                                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                                .unwrap_or_default()
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    Some(format!("{label}: {text}"))
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    if let Some(array) = value.as_array() {
        return array
            .iter()
            .map(value_to_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    text(Some(value))
}

fn date_for_db(value: &str) -> Value {
    let value = value.trim();
    if value.is_empty() || value == "-" {
        return Value::Null;
    }
    for separator in ["-", "/"] {
        let parts: Vec<&str> = value.split(separator).collect();
        if parts.len() == 3 {
            let (year, month, day) = if parts[0].len() == 4 {
                (
                    parts[0].parse::<i32>().ok(),
                    parts[1].parse::<u32>().ok(),
                    parts[2].parse::<u32>().ok(),
                )
            } else if separator == "/" || parts[2].len() == 4 {
                (
                    parts[2].parse::<i32>().ok(),
                    parts[1].parse::<u32>().ok(),
                    parts[0].parse::<u32>().ok(),
                )
            } else {
                (None, None, None)
            };
            if let (Some(year), Some(month), Some(day)) = (year, month, day)
                && valid_date(year, month, day)
            {
                return Value::String(format!("{year:04}-{month:02}-{day:02}"));
            }
        }
    }
    if value.len() <= 10 || !value.is_char_boundary(10) {
        return Value::Null;
    }
    datetime_for_db(Some(&Value::String(value.to_owned())))
        .and_then(|date| date.get(..10).map(str::to_owned))
        .map(Value::String)
        .unwrap_or(Value::Null)
}

fn valid_date(year: i32, month: u32, day: u32) -> bool {
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
        2 => 28,
        _ => return false,
    };
    day > 0 && day <= days
}

fn datetime_for_db(value: Option<&Value>) -> Option<String> {
    let raw = text(value);
    if raw.len() < 10 || !raw.is_char_boundary(10) {
        return None;
    }
    let time_part = &raw[10..];
    if time_part.contains('Z') || time_part.contains('+') || time_part.rfind('-').is_some() {
        let candidate = if raw.as_bytes().get(10) == Some(&b' ') {
            format!("{}T{}", &raw[..10], &raw[11..])
        } else {
            raw.clone()
        };
        if let Ok(parsed) = time::OffsetDateTime::parse(&candidate, &time::format_description::well_known::Rfc3339)
            && let Ok(jakarta) = time::UtcOffset::from_hms(7, 0, 0)
        {
            let local = parsed.to_offset(jakarta);
            if let Ok(formatted) = local.format(&time::format_description::well_known::Rfc3339) {
                return formatted.get(..19).map(|value| value.replace('T', " "));
            }
        }
    }
    let date = date_for_db(&raw[..10]);
    let date = date.as_str()?;
    if raw.len() == 10 {
        return Some(format!("{date} 00:00:00"));
    }
    let time_start = raw.find('T').or_else(|| raw.find(' '))? + 1;
    let time = raw.get(time_start..time_start + 8)?;
    let bytes = time.as_bytes();
    if bytes.len() != 8
        || bytes[2] != b':'
        || bytes[5] != b':'
        || !time[..2].bytes().all(|b| b.is_ascii_digit())
        || !time[3..5].bytes().all(|b| b.is_ascii_digit())
        || !time[6..8].bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let hour: u32 = time[..2].parse().ok()?;
    let minute: u32 = time[3..5].parse().ok()?;
    let second: u32 = time[6..8].parse().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(format!("{date} {time}"))
}

fn aldrete_text(anesthesia: &Map<String, Value>) -> String {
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
        format!("{label}: {}", {
            let value = text(anesthesia.get(*key));
            if value.is_empty() { "-".to_owned() } else { value }
        })
    })
    .collect::<Vec<_>>()
    .join("\n")
}

fn build_result_html(fields: &Map<String, Value>) -> String {
    fn escape(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#039;")
    }
    fn paragraph(fields: &Map<String, Value>, label: &str, key: &str) -> String {
        let value = text(fields.get(key));
        let value = if value.is_empty() { "-" } else { &value };
        format!(
            "<p><strong>{}:</strong> {}</p>",
            escape(label),
            escape(value).replace('\n', "<br />\n")
        )
    }
    let mut html = String::from("<h1>REKAM MEDIS MEDICAL CENTER</h1><h2>ANAMNESIS &amp; RIWAYAT KESEHATAN</h2>");
    for (label, key) in [
        ("Anamnesis / Keluhan Utama", "remote_anamnesis"),
        ("Diagnosis Utama", "remote_diagnosis"),
        ("Riwayat Penyakit Dahulu", "remote_past_medical_history"),
        ("Riwayat Penyakit Keluarga", "remote_family_history"),
        ("Riwayat Alergi", "remote_allergy_history"),
        ("Riwayat Pengobatan", "remote_medication_history"),
    ] {
        html.push_str(&paragraph(fields, label, key));
    }
    html.push_str("<h2>PEMERIKSAAN FISIK &amp; TANDA VITAL</h2>");
    for (label, key) in [
        ("Keadaan Umum", "remote_general_condition"),
        ("Kesadaran / GCS", "remote_gcs"),
        ("Tekanan Darah", "remote_blood_pressure"),
        ("Nadi", "remote_pulse"),
        ("Respirasi (RR)", "remote_respiratory_rate"),
        ("Suhu", "remote_temperature"),
        ("Saturasi O2", "remote_oxygen_saturation"),
    ] {
        html.push_str(&paragraph(fields, label, key));
    }
    html.push_str("<h2>TINDAKAN / OPERASI</h2>");
    for (label, key) in [
        ("Nama Tindakan", "remote_operation_name"),
        ("Waktu Mulai", "remote_operation_start_at"),
        ("Waktu Selesai", "remote_operation_end_at"),
        ("Langkah-Langkah Tindakan", "remote_operation_steps"),
        ("Hasil Operasi", "remote_operation_result"),
    ] {
        html.push_str(&paragraph(fields, label, key));
    }
    html.push_str("<h2>ANESTESI, OBAT, DAN PEMULIHAN</h2>");
    for (label, key) in [
        ("Jenis Anestesi", "remote_anesthesia_type"),
        ("Petugas Anestesi", "remote_anesthesia_officer"),
        ("Obat Pra-Operasi", "remote_preop_medications"),
        (
            "Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)",
            "remote_postop_medications",
        ),
        ("Aldrete Score", "remote_aldrete"),
    ] {
        html.push_str(&paragraph(fields, label, key));
    }
    html.push_str("<h2>PENUNJANG DAN SARAN</h2>");
    for (label, key) in [
        ("Hasil Laboratorium", "remote_laboratory_result"),
        ("Hasil Radiologi / X-Ray", "remote_radiology_result"),
        ("Obat-Obatan Post Operasi", "remote_supporting_medications"),
        ("Saran dan Anjuran Dokter", "remote_postop_advice"),
    ] {
        html.push_str(&paragraph(fields, label, key));
    }
    html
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
    let words = text
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    if ["minor", "kecil", "ringan"].iter().any(|key| words.contains(key)) {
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
    .any(|key| words.contains(key))
    {
        return "major".to_owned();
    }
    "minor".to_owned()
}

fn today_jakarta_compact() -> String {
    let offset = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
    let today = time::OffsetDateTime::now_utc().to_offset(offset).date();
    format!("{:04}{:02}{:02}", today.year(), today.month() as u8, today.day())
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

fn values_as_array(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(values) => values.clone(),
        Value::Object(values) => values.values().cloned().collect(),
        Value::String(encoded) => serde_json::from_str::<Value>(encoded)
            .ok()
            .map(|value| values_as_array(&value))
            .unwrap_or_default(),
        _ => Vec::new(),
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
        assert_eq!(mapped.columns["patient_gender"], "Laki-laki");
        assert_eq!(mapped.columns["remote_sync_state"], "needs_review");
        assert!(mapped.columns["record_code"].as_str().unwrap().starts_with("MR-20"));
        assert!(mapped.columns["record_code"].as_str().unwrap().ends_with("-436"));
    }

    #[test]
    fn maps_medical_fields_and_escapes_untrusted_html() {
        let mapped = normalize_record(&json!({
            "id":"safe-88",
            "tanggal_waktu":"2026-11-30 10:15:00",
            "nama_pasien":"<script>alert(1)</script>",
            "medical_details":{
                "pasien":{"tanggal_lahir":"31/12/1980", "citizen_id":"SYNTH-1"},
                "anamnesis":{"keluhan_utama":"<script>alert(1)</script>"},
                "anestesi":{"score_kesadaran":2},
                "tindakan":{"operation_type":"major", "nama_tindakan":"Operasi Synthetic"},
                "penunjang":{"lab":"Normal"}
            }
        }));
        assert_eq!(mapped.columns["patient_dob"], "1980-12-31");
        assert_eq!(mapped.columns["patient_citizen_id"], "SYNTH-1");
        assert_eq!(
            mapped.columns["remote_anamnesis"],
            "Keluhan Utama: <script>alert(1)</script>"
        );
        assert_eq!(
            mapped.columns["remote_aldrete"],
            "Kesadaran: 2\nMotorik: -\nMual/Muntah: -\nTekanan Darah: -\nPernapasan: -\nWarna Kulit: -"
        );
        assert_eq!(mapped.columns["remote_event_at"], "2026-11-30 10:15:00");
        assert_eq!(mapped.columns["operasi_type"], "major");
        let html = mapped.columns["medical_result_html"].as_str().unwrap();
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("<script>alert"));
    }

    #[test]
    fn converts_explicit_timestamps_to_jakarta_time() {
        let mapped = normalize_record(&json!({
            "id":"safe-89",
            "tanggal_waktu":"2026-11-30T20:15:00Z"
        }));
        assert_eq!(mapped.columns["remote_event_at"], "2026-12-01 03:15:00");
    }

    #[test]
    fn invalid_dates_are_not_normalized_or_recursed() {
        let mapped = normalize_record(&json!({
            "id":"safe-90",
            "tanggal_waktu":"2026-02-31 10:15:00",
            "medical_details":{"pasien":{"tanggal_lahir":"2026-02-31"}}
        }));
        assert_eq!(mapped.columns["patient_dob"], serde_json::Value::Null);
        assert_eq!(mapped.columns["remote_sync_state"], "needs_review");
    }

    #[test]
    fn decodes_json_string_team_details_and_text_members() {
        let mapped = normalize_record(&json!({
            "id":"safe-91",
            "medical_details":"{\"tim\":\"{\\\"asisten_1\\\":{\\\"name\\\":\\\"Synthetic Assistant\\\",\\\"citizen_id\\\":\\\"ASSIST-1\\\"},\\\"first_responder\\\":{\\\"name\\\":\\\"Synthetic Creator\\\",\\\"citizen_id\\\":\\\"CREATOR-1\\\"}}\",\"pasien\":{\"nama_pasien\":\"Synthetic Patient\"}}"
        }));
        assert_eq!(
            mapped.remote_assistants["asisten_1"]["remote_name"],
            "Synthetic Assistant"
        );
        assert_eq!(mapped.remote_first_responder["citizen_id"], "CREATOR-1");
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
