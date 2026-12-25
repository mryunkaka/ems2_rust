use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{IntoResponse, Json, Query, Request, Response, StatusCode};
use laravel::validation::invalid;

use super::{letter_registry, secretary_records};
use crate::{actions::letter_codes, models::UserRh};

#[laravel::query]
pub struct PreviewQuery {
    #[validate(one_of("incoming", "outgoing", "minutes", "files", "visits", "coordination", "confidential"))]
    kind: String,
    #[validate(date)]
    date: Option<String>,
    #[validate(max_length(160))]
    institution: Option<String>,
    #[validate(max_length(20))]
    category: Option<String>,
    incoming: Option<i64>,
    outgoing: Option<i64>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<PreviewQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let prefix = match query.kind.as_str() {
        "incoming" | "outgoing" | "minutes" => {
            letter_registry::access(&user).await?;
            match query.kind.as_str() {
                "incoming" => "SM",
                "outgoing" => "SK",
                _ => "NOT",
            }
        }
        "files" | "visits" | "coordination" | "confidential" => {
            secretary_records::access(&user).await?;
            match query.kind.as_str() {
                "files" => match query.category.as_deref() {
                    Some("proposal") => "PRP",
                    Some("cooperation") => "KER",
                    Some("contract") => "KTR",
                    Some("report") => "LPR",
                    _ => "FIL",
                },
                "visits" => "AGD",
                "coordination" => "KOR",
                _ if query.category.as_deref() == Some("outgoing") => "SKR",
                _ => "SMR",
            }
        }
        _ => {
            laravel::abort!(404);
        }
    };
    let date = match query.kind.as_str() {
        "incoming" | "outgoing" => None,
        _ => {
            if query.date.is_none() {
                invalid!(date => "Tanggal wajib diisi.");
            }
            query.date.as_deref()
        }
    };
    if matches!(query.kind.as_str(), "incoming" | "outgoing")
        && query.institution.as_deref().unwrap_or_default().trim().is_empty()
    {
        invalid!(institution => "Nama instansi wajib diisi.");
    }
    let resolved = if query.kind == "minutes" {
        let (division, _) = letter_registry::access(&user).await?;
        for (kind, id) in [("incoming", query.incoming), ("outgoing", query.outgoing)] {
            if let Some(id) = id {
                if !letter_registry::owned(kind, id, &division).await? {
                    laravel::abort!(403);
                }
            }
        }
        Some(letter_registry::minutes_institution(query.incoming, query.outgoing).await?)
    } else {
        None
    };
    let code = db::transaction(async |tx| {
        letter_codes::generate(
            tx,
            &query.kind,
            prefix,
            date,
            resolved.as_deref().or(query.institution.as_deref()).unwrap_or_default(),
            false,
        )
        .await
    })
    .await?;
    Ok(Json(serde_json::json!({ "code": code })))
}

#[laravel::input]
struct LegacyPreview {
    #[serde(rename = "type")]
    kind: Option<String>,
    institution_name: Option<String>,
    counterparty_name: Option<String>,
    date: Option<String>,
    incoming_letter_id: Option<String>,
    outgoing_letter_id: Option<String>,
    letter_direction: Option<String>,
    file_category: Option<String>,
}

pub async fn legacy(Authenticated(user): Authenticated<UserRh>, mut request: Request) -> laravel::Result<Response> {
    request.load_input().await?;
    let mut input: LegacyPreview = request.parse()?;
    for (key, value) in url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes()) {
        let field = match key.as_ref() {
            "type" => &mut input.kind,
            "institution_name" => &mut input.institution_name,
            "counterparty_name" => &mut input.counterparty_name,
            "date" => &mut input.date,
            "incoming_letter_id" => &mut input.incoming_letter_id,
            "outgoing_letter_id" => &mut input.outgoing_letter_id,
            "letter_direction" => &mut input.letter_direction,
            "file_category" => &mut input.file_category,
            _ => continue,
        };
        *field = Some(value.into_owned());
    }
    let kind = input.kind.as_deref().unwrap_or_default().trim().to_lowercase();
    let institution = input.institution_name.as_deref().unwrap_or_default().trim();
    let counterparty = input.counterparty_name.as_deref().unwrap_or_default().trim();
    let date = input.date.as_deref().unwrap_or_default().trim();
    let failure = |message: &str| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "success": false, "message": message
            })),
        )
            .into_response()
    };
    if kind.is_empty() {
        return Ok(failure("Tipe surat wajib diisi."));
    }
    let (local_kind, prefix) = match kind.as_str() {
        "incoming" => ("incoming", "SM"),
        "outgoing" => ("outgoing", "SK"),
        "minutes" => ("minutes", "NOT"),
        "visit_agenda" => ("visits", "AGD"),
        "internal_coordination" => ("coordination", "KOR"),
        "confidential" => ("confidential", "SMR"),
        "secretary_file" => ("files", "FIL"),
        _ => return Ok(failure("Tipe surat tidak dikenali.")),
    };
    let access = if matches!(local_kind, "incoming" | "outgoing" | "minutes") {
        Some(letter_registry::access(&user).await?)
    } else {
        secretary_records::access(&user).await?;
        None
    };
    if matches!(local_kind, "incoming" | "outgoing") && institution.is_empty() {
        return Ok(failure("Nama instansi wajib diisi."));
    }
    if !matches!(local_kind, "incoming" | "outgoing") {
        if date.is_empty() {
            return Ok(failure(match local_kind {
                "minutes" => "Tanggal notulen wajib diisi.",
                "visits" => "Tanggal agenda wajib diisi.",
                "coordination" => "Tanggal koordinasi wajib diisi.",
                "files" => "Tanggal file wajib diisi.",
                _ => "Tanggal surat wajib diisi.",
            }));
        }
        if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
            return Ok(failure("Tanggal tidak valid."));
        }
    }
    let mut prefix = prefix;
    if local_kind == "confidential" {
        if counterparty.is_empty() {
            return Ok(failure("Pengirim / penerima utama wajib diisi."));
        }
        prefix = match input
            .letter_direction
            .as_deref()
            .unwrap_or("incoming")
            .trim()
            .to_lowercase()
            .as_str()
        {
            "incoming" => "SMR",
            "outgoing" => "SKR",
            _ => return Ok(failure("Arah surat tidak valid.")),
        };
    }
    if local_kind == "files" {
        if counterparty.is_empty() {
            return Ok(failure("Pihak terkait wajib diisi."));
        }
        prefix = match input
            .file_category
            .as_deref()
            .unwrap_or("other")
            .trim()
            .to_lowercase()
            .as_str()
        {
            "proposal" => "PRP",
            "cooperation" => "KER",
            "contract" => "KTR",
            "report" => "LPR",
            "other" => "FIL",
            _ => return Ok(failure("Jenis file tidak valid.")),
        };
    }
    let mut resolved = None;
    if local_kind == "minutes" {
        let incoming = input
            .incoming_letter_id
            .as_deref()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0);
        let outgoing = input
            .outgoing_letter_id
            .as_deref()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0);
        if let Some((division, _)) = access.as_ref() {
            for (linked_kind, id) in [("incoming", incoming), ("outgoing", outgoing)] {
                if let Some(id) = id {
                    if !letter_registry::owned(linked_kind, id, division).await? {
                        return Ok((
                            StatusCode::FORBIDDEN,
                            Json(serde_json::json!({
                                "success": false, "message": "Akses ditolak."
                            })),
                        )
                            .into_response());
                    }
                }
            }
        }
        resolved = Some(letter_registry::minutes_institution(incoming, outgoing).await?);
    }
    let institution = resolved.as_deref().unwrap_or_else(|| {
        if matches!(local_kind, "files" | "confidential") {
            counterparty
        } else {
            institution
        }
    });
    let date = if matches!(local_kind, "incoming" | "outgoing") {
        None
    } else {
        Some(date)
    };
    let code =
        db::transaction(async |tx| letter_codes::generate(tx, local_kind, prefix, date, institution, false).await)
            .await?;
    Ok(Json(serde_json::json!({ "success": true, "code": code })).into_response())
}
