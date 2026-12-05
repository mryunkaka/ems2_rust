use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;
use time::{Date, format_description};

use crate::models::User;

#[laravel::query]
pub struct GenerateSuratCodeQuery {
    #[serde(rename = "type")]
    kind: Option<String>,
    institution_name: Option<String>,
    counterparty_name: Option<String>,
    date: Option<String>,
    incoming_letter_id: Option<i64>,
    outgoing_letter_id: Option<i64>,
    letter_direction: Option<String>,
    file_category: Option<String>,
    mode: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct GenerateSuratCodeInput {
    #[serde(rename = "type")]
    kind: Option<String>,
    institution_name: Option<String>,
    counterparty_name: Option<String>,
    date: Option<String>,
    incoming_letter_id: Option<i64>,
    outgoing_letter_id: Option<i64>,
    letter_direction: Option<String>,
    file_category: Option<String>,
    mode: Option<String>,
}

struct GenerateCodeParams {
    kind: Option<String>,
    institution_name: Option<String>,
    counterparty_name: Option<String>,
    date: Option<String>,
    incoming_letter_id: Option<i64>,
    outgoing_letter_id: Option<i64>,
    letter_direction: Option<String>,
    file_category: Option<String>,
    mode: Option<String>,
}

impl From<GenerateSuratCodeQuery> for GenerateCodeParams {
    fn from(query: GenerateSuratCodeQuery) -> Self {
        Self {
            kind: query.kind,
            institution_name: query.institution_name,
            counterparty_name: query.counterparty_name,
            date: query.date,
            incoming_letter_id: query.incoming_letter_id,
            outgoing_letter_id: query.outgoing_letter_id,
            letter_direction: query.letter_direction,
            file_category: query.file_category,
            mode: query.mode,
        }
    }
}

impl From<GenerateSuratCodeInput> for GenerateCodeParams {
    fn from(input: GenerateSuratCodeInput) -> Self {
        Self {
            kind: input.kind,
            institution_name: input.institution_name,
            counterparty_name: input.counterparty_name,
            date: input.date,
            incoming_letter_id: input.incoming_letter_id,
            outgoing_letter_id: input.outgoing_letter_id,
            letter_direction: input.letter_direction,
            file_category: input.file_category,
            mode: input.mode,
        }
    }
}

#[derive(laravel::db::FromRow)]
struct ExistingCode {
    code: String,
}

#[derive(Serialize)]
struct GeneratedCode {
    success: bool,
    code: String,
}

#[derive(Serialize)]
struct CodeError {
    success: bool,
    message: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodeKind {
    Incoming,
    Outgoing,
    Minutes,
    VisitAgenda,
    InternalCoordination,
    ConfidentialIncoming,
    ConfidentialOutgoing,
    SecretaryFile,
}

impl CodeKind {
    fn parse(query: &GenerateCodeParams) -> Result<Self, &'static str> {
        match query
            .kind
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "incoming" => Ok(Self::Incoming),
            "outgoing" => Ok(Self::Outgoing),
            "minutes" => Ok(Self::Minutes),
            "visit_agenda" => Ok(Self::VisitAgenda),
            "internal_coordination" => Ok(Self::InternalCoordination),
            "confidential" => {
                let direction = query
                    .letter_direction
                    .as_deref()
                    .unwrap_or("incoming")
                    .trim()
                    .to_ascii_lowercase();
                match direction.as_str() {
                    "incoming" => Ok(Self::ConfidentialIncoming),
                    "outgoing" => Ok(Self::ConfidentialOutgoing),
                    _ => Err("Arah surat tidak valid."),
                }
            }
            "secretary_file" => {
                match query
                    .file_category
                    .as_deref()
                    .unwrap_or("other")
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "proposal" | "cooperation" | "contract" | "report" | "other" => Ok(Self::SecretaryFile),
                    _ => Err("Jenis file tidak valid."),
                }
            }
            "" => Err("Tipe surat wajib diisi."),
            _ => Err("Tipe surat tidak dikenali."),
        }
    }

    fn needs_date(self) -> bool {
        !matches!(self, Self::Incoming | Self::Outgoing)
    }

    fn prefix(self, category: Option<&str>) -> &'static str {
        match self {
            Self::Incoming => "SM",
            Self::Outgoing => "SK",
            Self::Minutes => "NOT",
            Self::VisitAgenda => "AGD",
            Self::InternalCoordination => "KOR",
            Self::ConfidentialIncoming => "SMR",
            Self::ConfidentialOutgoing => "SKR",
            Self::SecretaryFile => match category.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
                "proposal" => "PRP",
                "cooperation" => "KER",
                "contract" => "KTR",
                "report" => "LPR",
                _ => "FIL",
            },
        }
    }
}

pub async fn generate(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<GenerateSuratCodeQuery>,
) -> Response {
    generate_code(user, query.into()).await
}

pub async fn generate_post(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<GenerateSuratCodeInput>,
) -> Response {
    let (input, _) = input.into_parts();
    generate_code(user, input.into()).await
}

async fn generate_code(user: User, query: GenerateCodeParams) -> Response {
    if !can_generate_surat_code(&user) {
        return code_error(403, "Akses ditolak.");
    }
    if query
        .mode
        .as_deref()
        .is_some_and(|mode| mode.eq_ignore_ascii_case("generate"))
    {
        return code_error(405, "Metode tidak diizinkan.");
    }

    let kind = match CodeKind::parse(&query) {
        Ok(kind) => kind,
        Err(message) => return code_error(422, message),
    };
    let is_secretary_file = kind == CodeKind::SecretaryFile;
    let counterparty = query.counterparty_name.as_deref().unwrap_or_default().trim();
    let institution = query.institution_name.as_deref().unwrap_or_default().trim();
    if matches!(kind, CodeKind::Incoming | CodeKind::Outgoing) && institution.is_empty() {
        return code_error(422, "Nama instansi wajib diisi.");
    }
    if kind.needs_date() && query.date.as_deref().unwrap_or_default().trim().is_empty() {
        let message = if is_secretary_file {
            "Tanggal file wajib diisi."
        } else if matches!(kind, CodeKind::ConfidentialIncoming | CodeKind::ConfidentialOutgoing) {
            "Tanggal surat wajib diisi."
        } else if kind == CodeKind::Minutes {
            "Tanggal notulen wajib diisi."
        } else if kind == CodeKind::VisitAgenda {
            "Tanggal agenda wajib diisi."
        } else {
            "Tanggal koordinasi wajib diisi."
        };
        return code_error(422, message);
    }
    if matches!(
        kind,
        CodeKind::ConfidentialIncoming | CodeKind::ConfidentialOutgoing | CodeKind::SecretaryFile
    ) && counterparty.is_empty()
    {
        let message = if is_secretary_file {
            "Pihak terkait wajib diisi."
        } else {
            "Pengirim / penerima utama wajib diisi."
        };
        return code_error(422, message);
    }

    let date = if kind.needs_date() {
        match query.date.as_deref().and_then(parse_code_date) {
            Some(date) => date,
            None => return code_error(422, "Tanggal surat tidak valid."),
        }
    } else {
        let today = laravel::now()
            .in_tz("Asia/Jakarta")
            .map(|now| now.format("%Y-%m-%d"))
            .unwrap_or_else(|_| laravel::now().format("%Y-%m-%d"));
        match parse_code_date(&today) {
            Some(date) => date,
            None => return code_error(500, "Tanggal surat tidak tersedia."),
        }
    };

    let institution = if kind == CodeKind::Minutes {
        match minutes_institution(
            query.outgoing_letter_id.unwrap_or_default(),
            query.incoming_letter_id.unwrap_or_default(),
        )
        .await
        {
            Ok(Some(value)) if !value.trim().is_empty() => value,
            Ok(_) => "SR".to_owned(),
            Err(_) => return code_error(422, "Data surat rujukan tidak tersedia."),
        }
    } else if matches!(
        kind,
        CodeKind::ConfidentialIncoming | CodeKind::ConfidentialOutgoing | CodeKind::SecretaryFile
    ) {
        counterparty.to_owned()
    } else {
        institution.to_owned()
    };

    let codes = match codes_for_month(kind, date.year(), date.month() as u8).await {
        Ok(codes) => codes,
        Err(_) => {
            tracing::error!("secretary letter-code sequence query failed");
            return code_error(500, "Nomor surat tidak dapat dibuat saat ini.");
        }
    };
    let next = next_sequence(&codes);
    let code = format!(
        "{next:03}/{prefix}-{institution}/RH/{month}/{year}",
        prefix = kind.prefix(query.file_category.as_deref()),
        institution = institution_abbreviation(&institution, "SR"),
        month = month_to_roman(date.month() as u8),
        year = date.year()
    );
    Json(GeneratedCode { success: true, code })
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .into_response()
}

fn can_generate_surat_code(user: &User) -> bool {
    if !user.role.trim().eq_ignore_ascii_case("staff") {
        return true;
    }
    let division = user
        .division
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(
        division.as_str(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris" | "division secretary"
    )
}

fn parse_code_date(value: &str) -> Option<Date> {
    let value = value.trim();
    let date_format = format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?;
    if let Ok(date) = Date::parse(value, &date_format) {
        return Some(date);
    }
    let datetime_format =
        format_description::parse_borrowed::<1>("[year]-[month]-[day] [hour]:[minute]:[second]").ok()?;
    if let Ok(datetime) = time::PrimitiveDateTime::parse(value, &datetime_format) {
        return Some(datetime.date());
    }
    let iso_datetime_format =
        format_description::parse_borrowed::<1>("[year]-[month]-[day]T[hour]:[minute]:[second]").ok()?;
    time::PrimitiveDateTime::parse(value, &iso_datetime_format)
        .ok()
        .map(|datetime| datetime.date())
}

fn institution_abbreviation(value: &str, fallback: &str) -> String {
    let normalized = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_uppercase()
            } else {
                ' '
            }
        })
        .collect::<String>();
    let stopwords = ["AND", "OF", "THE", "FOR", "TO", "DAN", "DI", "KE", "DE", "LA"];
    let parts = normalized
        .split_whitespace()
        .filter(|part| !stopwords.contains(part))
        .collect::<Vec<_>>();
    if parts.len() >= 2 {
        let abbreviation = parts
            .iter()
            .take(6)
            .filter_map(|part| part.chars().next())
            .collect::<String>();
        if !abbreviation.is_empty() {
            return abbreviation.chars().take(12).collect();
        }
    }
    parts
        .first()
        .copied()
        .or_else(|| normalized.split_whitespace().next())
        .map(|part| part.chars().take(3).collect())
        .filter(|part: &String| !part.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

fn month_to_roman(month: u8) -> &'static str {
    ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"]
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("I")
}

fn next_sequence(codes: &[String]) -> usize {
    let maximum = codes
        .iter()
        .filter_map(|code| {
            let (digits, _) = code.split_once('/')?;
            (digits.len() >= 3 && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| digits.parse::<usize>().ok())
                .flatten()
        })
        .max()
        .unwrap_or_default();
    codes.len().max(maximum) + 1
}

async fn codes_for_month(kind: CodeKind, year: i32, month: u8) -> laravel::Result<Vec<String>> {
    let rows: Vec<ExistingCode> = match kind {
        CodeKind::Incoming => laravel::db::query!("SELECT COALESCE(letter_code, '') AS code FROM incoming_letters WHERE YEAR(submitted_at) = {year} AND MONTH(submitted_at) = {month} ORDER BY id ASC").select_as().await?,
        CodeKind::Outgoing => laravel::db::query!("SELECT COALESCE(outgoing_code, '') AS code FROM outgoing_letters WHERE YEAR(created_at) = {year} AND MONTH(created_at) = {month} ORDER BY id ASC").select_as().await?,
        CodeKind::Minutes => laravel::db::query!("SELECT COALESCE(minutes_code, '') AS code FROM meeting_minutes WHERE YEAR(meeting_date) = {year} AND MONTH(meeting_date) = {month} ORDER BY id ASC").select_as().await?,
        CodeKind::VisitAgenda => laravel::db::query!("SELECT COALESCE(agenda_code, '') AS code FROM secretary_visit_agendas WHERE YEAR(visit_date) = {year} AND MONTH(visit_date) = {month} ORDER BY id ASC").select_as().await?,
        CodeKind::InternalCoordination => laravel::db::query!("SELECT COALESCE(coordination_code, '') AS code FROM secretary_internal_coordinations WHERE YEAR(coordination_date) = {year} AND MONTH(coordination_date) = {month} ORDER BY id ASC").select_as().await?,
        CodeKind::ConfidentialIncoming | CodeKind::ConfidentialOutgoing => laravel::db::query!("SELECT COALESCE(register_code, '') AS code FROM secretary_confidential_letters WHERE YEAR(letter_date) = {year} AND MONTH(letter_date) = {month} ORDER BY id ASC").select_as().await?,
        CodeKind::SecretaryFile => laravel::db::query!("SELECT COALESCE(file_code, '') AS code FROM secretary_file_records WHERE YEAR(document_date) = {year} AND MONTH(document_date) = {month} ORDER BY id ASC").select_as().await?,
    };
    Ok(rows.into_iter().map(|row| row.code).collect())
}

async fn minutes_institution(outgoing_id: i64, incoming_id: i64) -> laravel::Result<Option<String>> {
    if outgoing_id > 0 {
        let institution: Option<String> =
            laravel::db::query!("SELECT institution_name FROM outgoing_letters WHERE id = {outgoing_id} LIMIT 1")
                .scalar()
                .await?;
        if institution.as_deref().is_some_and(|value| !value.trim().is_empty()) {
            return Ok(institution);
        }
    }
    if incoming_id > 0 {
        let institution: Option<String> =
            laravel::db::query!("SELECT institution_name FROM incoming_letters WHERE id = {incoming_id} LIMIT 1")
                .scalar()
                .await?;
        if institution.as_deref().is_some_and(|value| !value.trim().is_empty()) {
            return Ok(institution);
        }
    }
    Ok(None)
}

fn code_error(status: u16, message: &'static str) -> Response {
    Json(CodeError {
        success: false,
        message,
    })
    .with_status(status)
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::{
        CodeKind, GenerateCodeParams, institution_abbreviation, month_to_roman, next_sequence, parse_code_date,
    };

    #[test]
    fn maps_legacy_types_prefixes_and_categories() {
        let query = |kind: &str, direction: Option<&str>, category: Option<&str>| GenerateCodeParams {
            kind: Some(kind.to_owned()),
            letter_direction: direction.map(str::to_owned),
            file_category: category.map(str::to_owned),
            institution_name: None,
            counterparty_name: None,
            date: None,
            incoming_letter_id: None,
            outgoing_letter_id: None,
            mode: None,
        };
        assert_eq!(
            CodeKind::parse(&query("incoming", None, None)).unwrap().prefix(None),
            "SM"
        );
        assert_eq!(
            CodeKind::parse(&query("confidential", Some("outgoing"), None))
                .unwrap()
                .prefix(None),
            "SKR"
        );
        assert_eq!(
            CodeKind::parse(&query("secretary_file", None, Some("cooperation")))
                .unwrap()
                .prefix(Some("cooperation")),
            "KER"
        );
        assert_eq!(
            CodeKind::parse(&query("secretary_file", None, Some("invalid"))),
            Err("Jenis file tidak valid.")
        );
    }

    #[test]
    fn formats_abbreviations_months_dates_and_next_sequence_like_php_helper() {
        assert_eq!(institution_abbreviation("Ministry of Health and Safety", "SR"), "MHS");
        assert_eq!(institution_abbreviation("Los Santos", "SR"), "LS");
        assert_eq!(institution_abbreviation("123 Clinic", "SR"), "1C");
        assert_eq!(institution_abbreviation("   !!!   ", "SR"), "SR");
        assert_eq!(month_to_roman(12), "XII");
        assert_eq!(month_to_roman(0), "I");
        assert_eq!(parse_code_date("2026-12-05 14:30:00").unwrap().year(), 2026);
        assert_eq!(parse_code_date("2026-12-05T14:30:00").unwrap().year(), 2026);
        assert_eq!(parse_code_date("2026-02-30"), None);
        assert_eq!(
            next_sequence(&["001/SM-RH".to_owned(), "004/SM-RH".to_owned(), "legacy".to_owned()]),
            5
        );
        assert_eq!(next_sequence(&["bad".to_owned(), "001/SM-RH".to_owned()]), 3);
    }
}
