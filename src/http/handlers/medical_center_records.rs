use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query};
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct Filters {
    #[validate(max_length(150))]
    search: Option<String>,
    #[validate(min_value(1), max_value(100000))]
    page: Option<i64>,
    include_api: Option<bool>,
}

#[derive(Serialize)]
struct Record {
    id: Option<i32>,
    snapshot: bool,
    date: Option<String>,
    remote: Option<String>,
    code: Option<String>,
    patient: String,
    dob: Option<String>,
    gender: Option<String>,
    blood: Option<String>,
    location: Option<String>,
    operation: Option<String>,
    diagnosis: Option<String>,
    anesthesia: Option<String>,
    state: Option<String>,
}

#[derive(Serialize)]
pub(super) struct ClinicalSection {
    title: &'static str,
    fields: Vec<(&'static str, Option<String>)>,
}

pub(super) fn clinical_sections(data: &serde_json::Value) -> Vec<ClinicalSection> {
    if !data.as_object().is_some_and(|fields| {
        fields
            .keys()
            .any(|key| key.starts_with("remote_") || key == "patient_blood_type")
    }) {
        return Vec::new();
    }
    let details = data["remote_medical_details_json"]
        .as_str()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .unwrap_or_default();
    let sections: &[(&str, &[(&str, &str)])] = &[
        (
            "Anamnesis & Riwayat Kesehatan",
            &[
                ("Anamnesis / Keluhan Utama", "remote_anamnesis"),
                ("Diagnosis Utama", "remote_diagnosis"),
                ("Riwayat Penyakit Dahulu", "remote_past_medical_history"),
                ("Riwayat Penyakit Keluarga", "remote_family_history"),
                ("Riwayat Alergi", "remote_allergy_history"),
                ("Riwayat Pengobatan", "remote_medication_history"),
            ],
        ),
        (
            "Pemeriksaan Fisik & TTV",
            &[
                ("Keadaan Umum", "remote_general_condition"),
                ("Kesadaran / GCS", "remote_gcs"),
                ("Tekanan Darah", "remote_blood_pressure"),
                ("Nadi", "remote_pulse"),
                ("Respirasi (RR)", "remote_respiratory_rate"),
                ("Suhu Body", "remote_temperature"),
                ("Saturasi O2", "remote_oxygen_saturation"),
                ("Golongan Darah", "patient_blood_type"),
            ],
        ),
        (
            "Tindakan / Operasi",
            &[
                ("Nama Tindakan", "remote_operation_name"),
                ("Waktu Mulai", "remote_operation_start_at"),
                ("Waktu Selesai", "remote_operation_end_at"),
                ("Langkah-Langkah Tindakan", "remote_operation_steps"),
                ("Hasil Operasi", "remote_operation_result"),
            ],
        ),
        (
            "Manajemen Anestesi & Table Score",
            &[
                ("Jenis Anestesi", "remote_anesthesia_type"),
                ("Petugas Anestesi", "remote_anesthesia_officer"),
                ("Obat Pra-Operasi", "remote_preop_medications"),
                (
                    "Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)",
                    "remote_postop_medications",
                ),
                ("Score Pemulihan Pasca Anestesi (Aldrete Score)", "remote_aldrete"),
            ],
        ),
        (
            "Penunjang, Obat & Saran Anjuran",
            &[
                ("Hasil Laboratorium", "remote_laboratory_result"),
                ("Hasil Radiologi / X-Ray", "remote_radiology_result"),
                ("Saran dan Anjuran Dokter", "remote_postop_advice"),
                ("Obat-Obatan Post Operasi", "remote_supporting_medications"),
            ],
        ),
    ];
    sections
        .iter()
        .map(|(title, fields)| ClinicalSection {
            title,
            fields: fields
                .iter()
                .map(|(label, key)| {
                    let value = data[*key].as_str().or_else(|| match *key {
                        "patient_blood_type" => data["blood"].as_str(),
                        "remote_supporting_medications" => data["medications"].as_str(),
                        _ => None,
                    });
                    let value = value.map(str::to_owned).or_else(|| {
                        if *key == "remote_supporting_medications" {
                            let medications = crate::actions::medical_center::list_text(&details["obat_obatan"]);
                            (!medications.is_empty()).then_some(medications)
                        } else {
                            None
                        }
                    });
                    (*label, value)
                })
                .collect(),
        })
        .collect()
}

fn authorize(user: &UserRh) -> laravel::Result<()> {
    if !user
        .unit_code
        .as_deref()
        .unwrap_or("roxwood")
        .eq_ignore_ascii_case(crate::http::unit_scope::hospital())
    {
        laravel::abort!(403);
    }
    Ok(())
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<Filters>,
) -> laravel::Result<Page> {
    authorize(&user)?;
    let hospital = crate::http::unit_scope::hospital();
    let search = filters.search.unwrap_or_default();
    let pattern = format!(
        "%{}%",
        search
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let page = filters.page.unwrap_or(1);
    let include_api = filters.include_api.unwrap_or(true);
    let offset = (page - 1) * 100;
    let count = db::query!(r#"WITH cache AS (
        SELECT s.*, CASE WHEN s.data->>'updated' ~ '^[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}} [0-9]{{2}}:[0-9]{{2}}:[0-9]{{2}}$'
          THEN (s.data->>'updated')::timestamp END AS source_updated
        FROM medical_center_source_cache s WHERE hospital_code={hospital} AND is_current
    ), records AS (
        SELECT remote_record_id AS remote,record_code AS code,patient_name AS patient,
          concat_ws(' ',remote_record_id,record_code,patient_name,data->>'diagnosis',data->>'operation',data->'payload'::text) AS searchable
        FROM cache s WHERE NOT ({include_api} AND EXISTS (
          SELECT 1 FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
          WHERE r.source_provider='medical_center' AND r.source_hospital={hospital} AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))={hospital}
            AND r.remote_record_id=s.remote_record_id AND r.remote_updated_at>s.source_updated
            AND coalesce(r.visibility_scope,'standard')='standard'))
        UNION ALL
        SELECT r.remote_record_id,r.record_code,r.patient_name,
          concat_ws(' ',r.remote_record_id,r.record_code,r.patient_name,r.remote_diagnosis,r.remote_operation_name,r.remote_payload_json)
        FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        WHERE coalesce(r.visibility_scope,'standard')='standard' AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))={hospital}
          AND r.source_provider='medical_center' AND r.source_hospital={hospital}
          AND ({include_api} OR NOT EXISTS (SELECT 1 FROM medical_center_source_cache WHERE hospital_code={hospital}))
          AND NOT EXISTS (SELECT 1 FROM cache s WHERE s.remote_record_id=r.remote_record_id
            AND (r.remote_updated_at IS NULL OR s.source_updated IS NULL OR r.remote_updated_at<=s.source_updated))
    ) SELECT count(*)::bigint AS count FROM records WHERE {search}='' OR searchable ILIKE {pattern}"#)
      .select_one().await?.unwrap().try_get::<i64>("count")?;
    let rows = db::query!(r#"WITH cache AS (
        SELECT s.*, CASE WHEN s.data->>'updated' ~ '^[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}} [0-9]{{2}}:[0-9]{{2}}:[0-9]{{2}}$'
          THEN (s.data->>'updated')::timestamp END AS source_updated
        FROM medical_center_source_cache s WHERE hospital_code={hospital} AND is_current
    ), records AS (
        SELECT NULL::integer AS id,true AS snapshot,event_at,remote_record_id AS remote,record_code AS code,patient_name AS patient,
          data->>'dob' AS dob,data->>'gender' AS gender,data->>'blood' AS blood,data->>'location' AS location,
          data->>'operation' AS operation,data->>'diagnosis' AS diagnosis,data->>'anesthesia' AS anesthesia,
          data->>'state' AS state,concat_ws(' ',remote_record_id,record_code,patient_name,data->>'diagnosis',data->>'operation',data->'payload'::text) AS searchable
        FROM cache s WHERE NOT ({include_api} AND EXISTS (
          SELECT 1 FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
          WHERE r.source_provider='medical_center' AND r.source_hospital={hospital} AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))={hospital}
            AND r.remote_record_id=s.remote_record_id AND r.remote_updated_at>s.source_updated
            AND coalesce(r.visibility_scope,'standard')='standard'))
        UNION ALL
        SELECT r.id,false,r.remote_event_at,r.remote_record_id,r.record_code,r.patient_name,r.patient_dob::text,
          r.patient_gender,r.patient_blood_type,r.remote_location,r.remote_operation_name,r.remote_diagnosis,
          r.remote_anesthesia_type,r.remote_sync_state,
          concat_ws(' ',r.remote_record_id,r.record_code,r.patient_name,r.remote_diagnosis,r.remote_operation_name,r.remote_payload_json)
        FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        WHERE coalesce(r.visibility_scope,'standard')='standard' AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))={hospital}
          AND r.source_provider='medical_center' AND r.source_hospital={hospital}
          AND ({include_api} OR NOT EXISTS (SELECT 1 FROM medical_center_source_cache WHERE hospital_code={hospital}))
          AND NOT EXISTS (SELECT 1 FROM cache s WHERE s.remote_record_id=r.remote_record_id
            AND (r.remote_updated_at IS NULL OR s.source_updated IS NULL OR r.remote_updated_at<=s.source_updated))
      ) SELECT *,to_char(event_at,'YYYY-MM-DD HH24:MI') AS date FROM records WHERE {search}='' OR searchable ILIKE {pattern}
      ORDER BY event_at DESC NULLS LAST,remote DESC LIMIT 100 OFFSET {offset}"#).select().await?
      .into_iter().map(|r| -> laravel::Result<Record> {
          let date: Option<String> = r.try_get("date")?;
          Ok(Record {
            id:r.try_get("id")?,snapshot:r.try_get("snapshot")?,date,
            remote:r.try_get("remote")?,code:r.try_get("code")?,patient:r.try_get("patient")?,
            dob:r.try_get("dob")?,gender:r.try_get("gender")?,blood:r.try_get("blood")?,
            location:r.try_get("location")?,operation:r.try_get("operation")?,diagnosis:r.try_get("diagnosis")?,
            anesthesia:r.try_get("anesthesia")?,state:r.try_get("state")?
          })
      }).collect::<laravel::Result<Vec<_>>>()?;
    let latest=db::query!("SELECT status,error_message IS NOT NULL AS has_error,pages_fetched FROM medical_record_api_sync_runs WHERE provider='medical_center' AND hospital_code={hospital} ORDER BY id DESC LIMIT 1")
      .select_one().await?.map(|r| -> laravel::Result<(String,bool,i64)> { Ok((r.try_get("status")?,r.try_get("has_error")?,r.try_get::<i64>("pages_fetched")?)) }).transpose()?;
    let cache_sync = db::query!("SELECT finished_at::text AS finished,records_received FROM medical_record_api_sync_runs WHERE provider='ems2_cache' AND hospital_code={hospital} AND status='synced' ORDER BY id DESC LIMIT 1")
        .select_one().await?.map(|r| -> laravel::Result<(String,i64)> { Ok((r.try_get("finished")?,r.try_get("records_received")?)) }).transpose()?;
    Ok(inertia::render(
        "MedicalCenterRecords",
        props! { rows,count,page,search,latest,include_api,cache_sync },
    ))
}

pub async fn source(
    Authenticated(user): Authenticated<UserRh>,
    Params(remote): Params<String>,
) -> laravel::Result<Page> {
    authorize(&user)?;
    let hospital = crate::http::unit_scope::hospital();
    let row = db::query!("SELECT record_code,patient_name,event_at::text AS event,data::text AS data,data->>'report_html' AS report,data->>'dob' AS dob,data->>'gender' AS gender,data->>'blood' AS blood,data->>'location' AS location,data->>'operation' AS operation,data->>'diagnosis' AS diagnosis,data->>'anesthesia' AS anesthesia,captured_at::text AS captured FROM medical_center_source_cache WHERE hospital_code={hospital} AND is_current AND remote_record_id={remote}")
      .select_one().await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    let code: String = row.try_get("record_code")?;
    let patient: String = row.try_get("patient_name")?;
    let report: Option<String> = row.try_get("report")?;
    let report = crate::http::handlers::medical_records::sanitize_medical_result(report.as_deref().unwrap_or(""));
    let data: serde_json::Value = serde_json::from_str(&row.try_get::<String>("data")?).unwrap_or_default();
    let sections = clinical_sections(&data);
    let patient_fields: Vec<(&str, Option<&str>)> = [
        ("No HP", "patient_phone"),
        ("Alamat", "patient_address"),
        ("Status Pasien", "patient_status"),
    ]
    .into_iter()
    .map(|(label, key)| (label, data[key].as_str()))
    .collect();
    let fields = [
        "event",
        "dob",
        "gender",
        "blood",
        "location",
        "operation",
        "diagnosis",
        "anesthesia",
        "captured",
    ]
    .into_iter()
    .map(|key| -> laravel::Result<(String, Option<String>)> { Ok((key.to_owned(), row.try_get(key)?)) })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "MedicalCenterSource",
        props! { code,patient,remote,report,fields,sections,patient_fields },
    ))
}
