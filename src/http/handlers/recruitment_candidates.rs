use laravel::auth::Authenticated;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor},
};

use crate::models::UserRh;
use crate::recruitment::assessment;
use std::collections::BTreeMap;

#[derive(Serialize)]
struct Candidate {
    id: i32,
    name: String,
    status: String,
    test_score: Option<f64>,
    interview_score: Option<String>,
    confidence: Option<String>,
    combined_score: Option<f64>,
    combined_preview: bool,
    decision_actor: Option<String>,
    decision_at: Option<String>,
    decision_revised: bool,
    interviewer: Option<String>,
    result: Option<String>,
    reason: Option<String>,
    batch: Option<i32>,
    created: String,
    locked: bool,
    reviewers: Vec<CandidateReviewer>,
}

#[derive(Serialize, Deserialize)]
struct CandidateReviewer {
    id: i32,
    name: String,
}

#[derive(Serialize)]
struct Portal {
    open: bool,
    message: Option<String>,
    batch: i32,
}

fn authorize(user: &UserRh) -> laravel::Result<()> {
    if crate::http::middleware::normalize_role(&user.role) == "staff" {
        laravel::abort!(403);
    }
    Ok(())
}

#[laravel::query]
pub struct CandidateListFilters {
    #[validate(one_of("all", "1", "2", "3", "4", "custom"))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(min_value(0), max_value(9999))]
    batch: Option<i32>,
    #[validate(max_length(100))]
    search: Option<String>,
    #[validate(one_of(
        "submitted",
        "ai_test",
        "ai_completed",
        "interview",
        "final_review",
        "accepted",
        "rejected"
    ))]
    status: Option<String>,
    #[validate(min_value(1), max_value(100000))]
    page: Option<i64>,
    per_page: Option<i64>,
    #[validate(one_of(
        "recent",
        "batch",
        "name",
        "status",
        "test",
        "interview",
        "confidence",
        "combined",
        "interviewer",
        "result"
    ))]
    sort: Option<String>,
    #[validate(one_of("asc", "desc"))]
    direction: Option<String>,
}

#[derive(Serialize)]
struct ListFilters {
    range: String,
    from: Option<String>,
    to: Option<String>,
    batch: i32,
    search: String,
    status: String,
    page: i64,
    per_page: i64,
    sort: String,
    direction: String,
}

pub async fn medical(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<CandidateListFilters>,
) -> laravel::Result<Page> {
    authorize(&user)?;
    page("medical_candidate", &user, filters).await
}

pub async fn assistant(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<CandidateListFilters>,
) -> laravel::Result<Page> {
    authorize(&user)?;
    page("assistant_manager", &user, filters).await
}

#[laravel::query]
pub struct ExportFilters {
    #[validate(one_of("all", "1", "2", "3", "4", "custom"))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(min_value(1), max_value(9999))]
    batch: Option<i32>,
    #[validate(max_length(100))]
    search: Option<String>,
    #[validate(one_of(
        "submitted",
        "ai_test",
        "ai_completed",
        "interview",
        "final_review",
        "accepted",
        "rejected"
    ))]
    status: Option<String>,
}

pub async fn medical_export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ExportFilters>,
) -> laravel::Result<Download> {
    authorize(&user)?;
    export("medical_candidate", filters).await
}

pub async fn legacy_export(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Download> {
    authorize(&user)?;
    export(
        "medical_candidate",
        ExportFilters {
            range: Some("all".into()),
            from: None,
            to: None,
            batch: None,
            search: None,
            status: None,
        },
    )
    .await
}

pub async fn assistant_export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ExportFilters>,
) -> laravel::Result<Download> {
    authorize(&user)?;
    export("assistant_manager", filters).await
}

async fn export(track: &str, filters: ExportFilters) -> laravel::Result<Download> {
    let range = filters.range.as_deref().unwrap_or("4");
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let week_offset = match range {
        "1" => 21,
        "2" => 14,
        "3" => 7,
        _ => 0,
    };
    let from = if range == "custom" { filters.from } else { None };
    let to = if range == "custom" { filters.to } else { None };
    let search = filters.search.unwrap_or_default().trim().to_owned();
    let pattern = format!("%{}%", search.replace('!', "!!").replace('%', "!%").replace('_', "!_"));
    let rows = db::query!(r#"SELECT a.ic_name,a.citizen_id,a.ic_phone,a.jenis_kelamin,a.status,
      to_char(a.created_at AT TIME ZONE 'Asia/Jakarta','DD Mon YYYY HH24:MI') AS created,
      t.score_total::float8 AS score_total,t.decision,t.answers_json,t.duration_seconds,
      a.rule_commitment,a.other_city_responsibility,a.motivation,i.is_locked,
      i.average_score::text AS interview,i.ml_confidence::text AS confidence,
      d.final_result,snapshot.status_label AS source_status,snapshot.ai_decision_label AS source_ai_decision,
      snapshot.outcome_and_interviewer AS source_outcome,snapshot.interview_score::float8 AS source_interview,
      snapshot.confidence_label AS source_confidence,snapshot.combined_score::float8 AS source_combined,
      (SELECT string_agg(DISTINCT u.full_name, ', ' ORDER BY u.full_name)
        FROM applicant_interview_scores s JOIN user_rh u ON u.id=s.hr_id WHERE s.applicant_id=a.id) AS interviewer
      FROM medical_applicants a
      LEFT JOIN LATERAL (SELECT score_total,decision,answers_json,duration_seconds FROM ai_test_results WHERE applicant_id=a.id ORDER BY id DESC LIMIT 1) t ON true
      LEFT JOIN applicant_interview_results i ON i.applicant_id=a.id
      LEFT JOIN applicant_final_decisions d ON d.applicant_id=a.id
      LEFT JOIN candidate_source_exports snapshot ON snapshot.applicant_id=a.id AND snapshot.is_current
      WHERE coalesce(nullif(a.recruitment_type,''),'medical_candidate')={track}
        AND ({search}='' OR a.ic_name ILIKE {pattern} ESCAPE '!' OR EXISTS (
          SELECT 1 FROM applicant_interview_scores s JOIN user_rh u ON u.id=s.hr_id
          WHERE s.applicant_id=a.id AND u.full_name ILIKE {pattern} ESCAPE '!'))
        AND ({filters.batch}::integer IS NULL OR a.ga_batch={filters.batch})
        AND ({filters.status}::text IS NULL OR a.status={filters.status})
        AND ({range} IN ('all','custom') OR
          (a.created_at AT TIME ZONE 'Asia/Jakarta')::date >=
            date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - {week_offset}
          AND (a.created_at AT TIME ZONE 'Asia/Jakarta')::date <
            date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - {week_offset} + 7)
        AND ({from}::date IS NULL OR (a.created_at AT TIME ZONE 'Asia/Jakarta')::date >= {from}::date)
        AND ({to}::date IS NULL OR (a.created_at AT TIME ZONE 'Asia/Jakarta')::date <= {to}::date)
      ORDER BY a.created_at DESC,a.id DESC"#).select().await?;
    let mut values = Vec::new();
    for r in rows {
        let source_status = r.try_get::<Option<String>>("source_status")?;
        let stored_score = r.try_get::<Option<f64>>("score_total")?;
        let stored_decision = r.try_get::<Option<String>>("decision")?;
        let recomputed = if source_status.is_none() {
            export_assessment(
                track == "assistant_manager",
                r.try_get::<Option<String>>("answers_json")?.as_deref(),
                r.try_get::<Option<i32>>("duration_seconds")?.unwrap_or(0),
                r.try_get::<Option<String>>("rule_commitment")?.as_deref().unwrap_or(""),
                r.try_get::<Option<String>>("other_city_responsibility")?
                    .as_deref()
                    .unwrap_or("-"),
                r.try_get::<Option<String>>("motivation")?.as_deref().unwrap_or(""),
            )
        } else {
            None
        };
        let (score, decision) = recomputed
            .map(|a| (Some(a.total), Some(a.decision)))
            .unwrap_or((stored_score, stored_decision));
        values.push((
            r.try_get::<String>("ic_name")?,
            r.try_get::<Option<String>>("citizen_id")?,
            r.try_get::<String>("ic_phone")?,
            r.try_get::<Option<String>>("jenis_kelamin")?,
            r.try_get::<Option<String>>("created")?,
            r.try_get::<Option<String>>("status")?,
            score,
            decision,
            r.try_get::<Option<String>>("interview")?,
            r.try_get::<Option<String>>("confidence")?,
            r.try_get::<Option<String>>("final_result")?,
            r.try_get::<Option<String>>("interviewer")?,
            source_status,
            r.try_get::<Option<String>>("source_ai_decision")?,
            r.try_get::<Option<String>>("source_outcome")?,
            r.try_get::<Option<f64>>("source_interview")?,
            r.try_get::<Option<String>>("source_confidence")?,
            r.try_get::<Option<f64>>("source_combined")?,
            r.try_get::<Option<i16>>("is_locked")?.unwrap_or(0) == 1,
        ));
    }
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Calon Kandidat")?;
        let title = Format::new()
            .set_bold()
            .set_font_size(16)
            .set_font_color(Color::RGB(0x0F766E))
            .set_align(FormatAlign::Center);
        let subtitle = Format::new()
            .set_bold()
            .set_font_color(Color::RGB(0x64748B))
            .set_align(FormatAlign::Center);
        let header = Format::new()
            .set_bold()
            .set_font_color(Color::White)
            .set_background_color(Color::RGB(0x0D9488))
            .set_align(FormatAlign::Center)
            .set_border(FormatBorder::Thin)
            .set_border_color(Color::RGB(0x99F6E4));
        sheet.merge_range(0, 0, 0, 12, "EXPORT CALON KANDIDAT EMS", &title)?;
        let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
            .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
        sheet.merge_range(
            1,
            0,
            1,
            12,
            &format!(
                "{} Hospital • Generated {}",
                crate::http::unit_scope::hospital_name(),
                now.format("%d %b %Y %H:%M")
            ),
            &subtitle,
        )?;
        sheet.merge_range(2, 0, 2, 12, &format!("Total Kandidat: {}", values.len()), &subtitle)?;
        sheet.set_row_height(0, 28)?;
        sheet.set_row_height(1, 20)?;
        sheet.set_row_height(2, 18)?;
        sheet.set_row_height(3, 8)?;
        sheet.set_zoom(85);
        for (col, title) in [
            "No",
            "Nama IC",
            "Citizen ID",
            "No. Telepon",
            "Jenis Kelamin",
            "Tanggal Daftar",
            "Status",
            "Skor AI",
            "Keputusan AI",
            "Skor Interview",
            "Confidence",
            "Skor Gabungan",
            "Hasil / Interviewer",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(4, col as u16, *title)?;
        }
        sheet.set_range_format(4, 0, 4, 12, &header)?;
        let row_format = |color| {
            Format::new()
                .set_background_color(Color::RGB(color))
                .set_border(FormatBorder::Thin)
                .set_border_color(Color::RGB(0xCBD5E1))
                .set_align(FormatAlign::Center)
                .set_align(FormatAlign::VerticalCenter)
        };
        let rows = [row_format(0xF8FAFC), row_format(0xFFFFFF)];
        let left = [
            rows[0].clone().set_align(FormatAlign::Left),
            rows[1].clone().set_align(FormatAlign::Left),
        ];
        let wrapped = [left[0].clone().set_text_wrap(), left[1].clone().set_text_wrap()];
        for (
            i,
            (
                name,
                citizen,
                phone,
                gender,
                created,
                status,
                score,
                decision,
                interview,
                confidence,
                result,
                interviewer,
                source_status,
                source_ai_decision,
                source_outcome,
                source_interview,
                source_confidence,
                source_combined,
                interview_locked,
            ),
        ) in values.iter().enumerate()
        {
            let row = (i + 5) as u32;
            sheet.write_number(row, 0, (i + 1) as f64)?;
            if let Some(score) = score.filter(|score| *score > 0.0) {
                sheet.write_number(row, 7, score)?;
            } else {
                sheet.write_string(row, 7, "-")?;
            }
            let combined = if source_status.is_some() {
                *source_combined
            } else {
                (*interview_locked)
                    .then(|| {
                        combined_score(
                            Some(score.unwrap_or(0.0)),
                            Some(interview.as_deref().unwrap_or("0")),
                            Some(confidence.as_deref().unwrap_or("0")),
                        )
                    })
                    .flatten()
            };
            if let Some(combined) = combined {
                sheet.write_number(row, 11, combined)?;
            }
            let outcome = result
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .or(decision.as_deref());
            let outcome = export_decision_label(outcome);
            let outcome = match interviewer.as_deref().filter(|name| !name.is_empty()) {
                Some(name) => format!("{outcome}\n{name}"),
                None => outcome,
            };
            let outcome = source_outcome.as_deref().unwrap_or(&outcome);
            let status = export_status_label(status.as_deref());
            let decision = export_decision_label(decision.as_deref());
            let status = source_status.as_deref().unwrap_or(&status);
            let decision = source_ai_decision.as_deref().unwrap_or(&decision);
            let interview_number = if source_status.is_some() {
                *source_interview
            } else {
                interview.as_deref().and_then(|value| value.parse::<f64>().ok())
            };
            if let Some(number) = interview_number.filter(|number| *number > 0.0) {
                sheet.write_number(row, 9, number)?;
            } else {
                sheet.write_string(row, 9, "-")?;
            }
            let confidence = confidence
                .as_deref()
                .and_then(|value| value.trim_end_matches('%').parse::<f64>().ok())
                .filter(|value| *value > 0.0)
                .map(|value| format!("{value}%"))
                .unwrap_or_else(|| "-".into());
            let confidence = if source_status.is_some() {
                source_confidence.as_deref().unwrap_or("-")
            } else {
                &confidence
            };
            for (col, value) in [
                (1, name.as_str()),
                (2, citizen.as_deref().unwrap_or("-")),
                (3, phone.as_str()),
                (4, gender.as_deref().unwrap_or("-")),
                (5, created.as_deref().unwrap_or("-")),
                (6, status),
                (8, decision),
                (10, confidence),
                (12, outcome),
            ] {
                sheet.write_string(row, col, value)?;
            }
            if combined.is_none() {
                sheet.write_string(row, 11, "-")?;
            }
            let style = i % 2;
            sheet.set_range_format(row, 0, row, 12, &rows[style])?;
            sheet.set_range_format(row, 1, row, 5, &left[style])?;
            sheet.set_cell_format(row, 12, &wrapped[style])?;
            sheet.set_row_height(row, 36)?;
        }
        sheet.set_freeze_panes(4, 0)?;
        sheet.autofilter(4, 0, (values.len() + 4) as u32, 12)?;
        for (column, width) in [6, 24, 18, 16, 16, 20, 18, 12, 20, 14, 14, 14, 38]
            .into_iter()
            .enumerate()
        {
            sheet.set_column_width(column as u16, width)?;
        }
        workbook.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    Ok(Download::new(
        format!("calon_kandidat_ems_{}.xlsx", now.format("%Y-%m-%d_%H-%M-%S")),
        bytes,
    ))
}

pub(crate) struct OrderedAnswers(pub(crate) Vec<(u32, String)>);

impl<'de> Deserialize<'de> for OrderedAnswers {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct AnswersVisitor;
        impl<'de> Visitor<'de> for AnswersVisitor {
            type Value = OrderedAnswers;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an object of question IDs and answers")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<u32, String>()? {
                    entries.push(entry);
                }
                Ok(OrderedAnswers(entries))
            }
        }
        deserializer.deserialize_map(AnswersVisitor)
    }
}

fn export_words(value: &str) -> String {
    value
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn export_status_label(value: Option<&str>) -> String {
    match value.unwrap_or_default() {
        "ai_completed" => "Menunggu".into(),
        "interview" => "Interview".into(),
        "final_review" => "Final Review".into(),
        "accepted" => "Diterima".into(),
        "rejected" => "Ditolak".into(),
        "" => "-".into(),
        value => export_words(value),
    }
}

fn export_decision_label(value: Option<&str>) -> String {
    let value = value.unwrap_or_default().trim().to_lowercase();
    match value.as_str() {
        "recommended" => "Direkomendasikan".into(),
        "not_recommended" => "Tidak Direkomendasikan".into(),
        "follow_up_required" => "Perlu Tindak Lanjut".into(),
        "lolos" => "Lolos".into(),
        "tidak_lolos" => "Tidak Lolos".into(),
        "proceed" => "Lanjut Interview".into(),
        "reject" => "Ditolak Sistem".into(),
        "" => "-".into(),
        value => export_words(value),
    }
}

fn export_assessment(
    assistant: bool,
    answers: Option<&str>,
    duration: i32,
    rule: &str,
    responsibility: &str,
    motivation: &str,
) -> Option<assessment::Assessment> {
    let OrderedAnswers(entries) = serde_json::from_str(answers?).ok()?;
    if entries.is_empty() {
        return None;
    }
    let order: Vec<_> = entries.iter().map(|(_, answer)| answer.as_str()).collect();
    let answers: BTreeMap<_, _> = entries.iter().cloned().collect();
    Some(assessment::evaluate_with_answer_order(
        assistant,
        &answers,
        &order,
        duration,
        rule,
        responsibility,
        motivation,
    ))
}

fn combined_score(test: Option<f64>, interview: Option<&str>, confidence: Option<&str>) -> Option<f64> {
    let test = test?;
    let interview = interview?.parse::<f64>().ok()?;
    let confidence = confidence?.trim_end_matches('%').parse::<f64>().ok()?;
    let score = 0.3 * test + 0.6 * interview + 0.1 * confidence;
    Some((score * 100.0).round() / 100.0)
}

async fn page(track: &str, user: &UserRh, input: CandidateListFilters) -> laravel::Result<Page> {
    let can_manage_portal = if track == "assistant_manager" {
        can_manage_assistant_portal(user).await?
    } else {
        can_manage_portal(user).await?
    };
    let can_manage_decisions = can_manage_candidate_decisions(user).await?;
    let can_interview = super::candidate_interviews::can_interview(user).await?;
    let can_finish_interview = super::promotion_requirements::can_manage(user);
    let can_delete = super::candidate_interviews::can_delete_candidate(user, track).await?;
    let can_manage_sessions =
        track == "medical_candidate" && super::candidate_interviews::can_manage_sessions(user).await?;
    let row =
        db::query!("SELECT is_open,closed_message,current_batch FROM recruitment_portal_settings WHERE track={track}")
            .select_one()
            .await?;
    let portal = match row {
        Some(r) => Portal {
            open: r.try_get::<i16>("is_open")? == 1,
            message: r.try_get("closed_message")?,
            batch: r.try_get("current_batch")?,
        },
        None => Portal {
            open: track != "assistant_manager",
            message: None,
            batch: 1,
        },
    };
    let range = input
        .range
        .unwrap_or_else(|| if track == "assistant_manager" { "all" } else { "4" }.into());
    if range == "custom" && (input.from.is_none() || input.to.is_none() || input.from > input.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let batch = input
        .batch
        .unwrap_or(if track == "assistant_manager" { portal.batch } else { 0 });
    let mut available_batches = Vec::<i32>::new();
    if track == "assistant_manager" {
        let rows = db::query!(
            r#"SELECT DISTINCT a.ga_batch FROM medical_applicants a
          WHERE a.recruitment_type='assistant_manager' AND a.ga_batch IS NOT NULL
          AND (nullif(a.citizen_id,'') IS NULL OR NOT EXISTS (
            SELECT 1 FROM medical_applicants newer WHERE newer.recruitment_type='assistant_manager'
            AND newer.citizen_id=a.citizen_id AND newer.id>a.id))
          ORDER BY a.ga_batch DESC"#
        )
        .select()
        .await?;
        for row in rows {
            available_batches.push(row.try_get("ga_batch")?);
        }
        if !available_batches.contains(&portal.batch) {
            available_batches.push(portal.batch);
            available_batches.sort_unstable_by(|a, b| b.cmp(a));
        }
    }
    let search = input.search.unwrap_or_default().trim().to_owned();
    let pattern = format!("%{}%", search.replace('!', "!!").replace('%', "!%").replace('_', "!_"));
    let status = input.status.unwrap_or_default();
    let from = if range == "custom" { input.from.clone() } else { None };
    let to = if range == "custom" { input.to.clone() } else { None };
    let page = input.page.unwrap_or(1);
    let per_page = input
        .per_page
        .filter(|n| matches!(*n, 10 | 25 | 50 | 100))
        .unwrap_or(10);
    let sort = input.sort.unwrap_or_else(|| "recent".into());
    let direction = input.direction.unwrap_or_else(|| "desc".into());
    // Test and composite scores are recalculated from the answers below, before pagination.
    let limit = (sort == "recent").then_some(per_page);
    let offset = if limit.is_some() { (page - 1) * per_page } else { 0 };
    let week_offset = match range.as_str() {
        "1" => 21,
        "2" => 14,
        "3" => 7,
        _ => 0,
    };

    let rows = db::query!(
        r#"WITH clock AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today)
        SELECT count(*) OVER() AS total,a.id,a.ic_name,a.status,a.ga_batch,
        to_char(a.created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS created,
        t.score_total::float8 AS score_total, t.decision,t.answers_json,t.duration_seconds,
        a.rule_commitment,a.other_city_responsibility,a.motivation,
        i.average_score::text AS interview_score, i.ml_confidence::text AS confidence,
        i.is_locked, d.final_result,d.override_reason,d.decided_by,
        to_char(d.decided_at AT TIME ZONE 'Asia/Jakarta','DD Mon YYYY HH24:MI') AS decided_at,
        d.revised_by,to_char(d.revised_at,'DD Mon YYYY HH24:MI') AS revised_at,
        (SELECT string_agg(DISTINCT u.full_name, ', ' ORDER BY u.full_name)
         FROM applicant_interview_scores s JOIN user_rh u ON u.id=s.hr_id WHERE s.applicant_id=a.id) AS interviewer,
        (SELECT COALESCE(json_agg(json_build_object('id', reviewers.hr_id, 'name', reviewers.full_name)
            ORDER BY reviewers.full_name, reviewers.hr_id), '[]'::json)::text
         FROM (SELECT DISTINCT s.hr_id,u.full_name FROM applicant_interview_scores s
               JOIN user_rh u ON u.id=s.hr_id WHERE s.applicant_id=a.id) reviewers) AS reviewers
        FROM medical_applicants a
        LEFT JOIN LATERAL (SELECT score_total,decision,answers_json,duration_seconds FROM ai_test_results WHERE applicant_id=a.id ORDER BY id DESC LIMIT 1) t ON true
        LEFT JOIN applicant_interview_results i ON i.applicant_id=a.id
        LEFT JOIN applicant_final_decisions d ON d.applicant_id=a.id
        CROSS JOIN clock
        WHERE coalesce(nullif(a.recruitment_type,''),'medical_candidate')={track}
          AND ({track}<>'assistant_manager' OR nullif(a.citizen_id,'') IS NULL OR NOT EXISTS (
            SELECT 1 FROM medical_applicants newer
            WHERE newer.recruitment_type='assistant_manager' AND newer.citizen_id=a.citizen_id AND newer.id>a.id))
          AND ({search}='' OR a.ic_name ILIKE {pattern} ESCAPE '!' OR EXISTS (
            SELECT 1 FROM applicant_interview_scores s JOIN user_rh u ON u.id=s.hr_id
            WHERE s.applicant_id=a.id AND u.full_name ILIKE {pattern} ESCAPE '!'))
          AND ({status}='' OR a.status={status}) AND ({batch}=0 OR a.ga_batch={batch})
          AND ({range}='all' OR
            ({range}='custom' AND (a.created_at AT TIME ZONE 'Asia/Jakarta')::date BETWEEN {from}::date AND {to}::date)
            OR ({range} IN ('1','2','3','4') AND (a.created_at AT TIME ZONE 'Asia/Jakarta')::date >=
              date_trunc('week',today)::date - {week_offset}
              AND (a.created_at AT TIME ZONE 'Asia/Jakarta')::date < date_trunc('week',today)::date - {week_offset} + 7))
        ORDER BY CASE WHEN {track}='assistant_manager' THEN a.ga_batch END DESC NULLS LAST,
        a.created_at DESC,a.id DESC LIMIT {limit}::bigint OFFSET {offset}"#
    ).select().await?;
    let total = rows
        .first()
        .map(|r| r.try_get::<i64>("total"))
        .transpose()?
        .unwrap_or(0);
    let filters = ListFilters {
        range,
        from,
        to,
        batch,
        search,
        status,
        page,
        per_page,
        sort,
        direction,
    };
    let mut candidates = rows
        .into_iter()
        .map(|r| -> laravel::Result<Candidate> {
            let reviewers: String = r.try_get("reviewers")?;
            let stored_score: Option<f64> = r.try_get("score_total")?;
            let stored_decision: Option<String> = r.try_get("decision")?;
            let assessment = export_assessment(
                track == "assistant_manager",
                r.try_get::<Option<String>>("answers_json")?.as_deref(),
                r.try_get::<Option<i32>>("duration_seconds")?.unwrap_or(0),
                r.try_get::<Option<String>>("rule_commitment")?.as_deref().unwrap_or(""),
                r.try_get::<Option<String>>("other_city_responsibility")?
                    .as_deref()
                    .unwrap_or("-"),
                r.try_get::<Option<String>>("motivation")?.as_deref().unwrap_or(""),
            );
            let (test_score, ai_decision) = assessment
                .map(|a| (Some(a.total), Some(a.decision)))
                .unwrap_or((stored_score, stored_decision));
            let interview_score: Option<String> = r.try_get("interview_score")?;
            let confidence: Option<String> = r.try_get("confidence")?;
            let locked = r.try_get::<Option<i16>>("is_locked")? == Some(1);
            let interview = interview_score
                .as_deref()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or_default();
            let reviewers: Vec<CandidateReviewer> = serde_json::from_str(&reviewers).unwrap_or_default();
            let combined_preview = track == "medical_candidate" && !locked && !reviewers.is_empty() && interview > 0.0;
            let combined_score = (locked || combined_preview).then(|| {
                let confidence = confidence
                    .as_deref()
                    .and_then(|v| v.trim_end_matches('%').parse::<f64>().ok())
                    .unwrap_or_default();
                assessment::rounded_composite(interview * 0.6 + test_score.unwrap_or_default() * 0.3 + confidence * 0.1)
            });
            let final_result: Option<String> = r.try_get("final_result")?;
            let reason: Option<String> = r.try_get("override_reason")?;
            let revised_by: Option<String> = r.try_get("revised_by")?;
            let revised_at: Option<String> = r.try_get("revised_at")?;
            let decision_revised = revised_by.as_ref().is_some_and(|v| !v.is_empty()) && revised_at.is_some();
            let show_decision =
                final_result.as_deref() == Some("lolos") && reason.as_ref().is_some_and(|v| !v.is_empty());
            let (decision_actor, decision_at) = if decision_revised {
                (revised_by, revised_at)
            } else if show_decision {
                (r.try_get("decided_by")?, r.try_get("decided_at")?)
            } else {
                (None, None)
            };
            Ok(Candidate {
                id: r.try_get("id")?,
                name: r.try_get("ic_name")?,
                status: r.try_get::<Option<String>>("status")?.unwrap_or_default(),
                test_score,
                interview_score,
                confidence,
                combined_score,
                combined_preview,
                decision_actor,
                decision_at,
                decision_revised,
                interviewer: r.try_get("interviewer")?,
                result: final_result.or(ai_decision),
                reason,
                batch: r.try_get("ga_batch")?,
                created: r.try_get::<Option<String>>("created")?.unwrap_or_default(),
                locked,
                reviewers,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    if filters.sort != "recent" {
        let numeric = |v: &Option<String>| v.as_deref().and_then(|s| s.trim_end_matches('%').parse::<f64>().ok());
        candidates.sort_by(|a, b| {
            let order = match filters.sort.as_str() {
                "batch" => a.batch.cmp(&b.batch),
                "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                "status" => a.status.cmp(&b.status),
                "test" => a
                    .test_score
                    .partial_cmp(&b.test_score)
                    .unwrap_or(std::cmp::Ordering::Equal),
                "interview" => numeric(&a.interview_score)
                    .partial_cmp(&numeric(&b.interview_score))
                    .unwrap_or(std::cmp::Ordering::Equal),
                "confidence" => numeric(&a.confidence)
                    .partial_cmp(&numeric(&b.confidence))
                    .unwrap_or(std::cmp::Ordering::Equal),
                "combined" => a
                    .combined_score
                    .partial_cmp(&b.combined_score)
                    .unwrap_or(std::cmp::Ordering::Equal),
                "interviewer" => a.interviewer.cmp(&b.interviewer),
                "result" => a.result.cmp(&b.result),
                _ => std::cmp::Ordering::Equal,
            };
            if filters.direction == "desc" {
                order.reverse()
            } else {
                order
            }
        });
        candidates = candidates
            .into_iter()
            .skip(((page - 1) * per_page) as usize)
            .take(per_page as usize)
            .collect();
    }
    Ok(inertia::render(
        "RecruitmentCandidates",
        props! {candidates,portal,track,can_manage_portal,can_manage_decisions,can_delete,can_manage_sessions,can_interview,can_finish_interview,filters,total,available_batches},
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct PortalInput {
    pub open: bool,
    #[validate(max_length(1000))]
    pub message: Option<String>,
    #[validate(min_value(1), max_value(9999))]
    pub batch: i32,
}

pub async fn medical_portal(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PortalInput>,
) -> laravel::Result<Redirect> {
    authorize_portal(&user).await?;
    save_portal(&user, "medical_candidate", form).await
}

pub async fn assistant_portal(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PortalInput>,
) -> laravel::Result<Redirect> {
    authorize_assistant_portal(&user).await?;
    save_portal(&user, "assistant_manager", form).await
}

async fn authorize_assistant_portal(user: &UserRh) -> laravel::Result<()> {
    if !can_manage_assistant_portal(user).await? {
        laravel::abort!(403);
    }
    Ok(())
}

async fn can_manage_assistant_portal(user: &UserRh) -> laravel::Result<bool> {
    use crate::http::middleware::{normalize_division, normalize_role};
    let division = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .and_then(|row| row.try_get::<Option<String>>("division").ok().flatten());
    let division = normalize_division(division.as_deref().unwrap_or_default());
    Ok(normalize_role(&user.role) != "staff"
        && (user.is_programmer_roxwood()
            || matches!(division.as_str(), "general affair" | "executive" | "human resource")))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AssistantLegacyAction {
    ai_decision: Option<String>,
    finish_interview: Option<String>,
    delete_ga_candidate_permanently: Option<String>,
    save_ga_recruitment_portal_settings: Option<String>,
    applicant_id: Option<i32>,
    portal_status: Option<String>,
    #[validate(max_length(1000))]
    closed_message: Option<String>,
    #[validate(min_value(1), max_value(9999))]
    current_batch: Option<i32>,
}

pub async fn assistant_legacy(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<AssistantLegacyAction>,
) -> laravel::Result<Redirect> {
    use crate::http::middleware::normalize_role;
    if normalize_role(&user.role) == "staff" {
        laravel::abort!(403);
    }
    let actions = [
        form.ai_decision.is_some(),
        form.finish_interview.is_some(),
        form.delete_ga_candidate_permanently.is_some(),
        form.save_ga_recruitment_portal_settings.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if actions != 1 {
        invalid!(applicant_id => "Permintaan kandidat tidak valid.");
    }
    if form.save_ga_recruitment_portal_settings.is_some() {
        authorize_assistant_portal(&user).await?;
        let open = match form.portal_status.as_deref() {
            Some("open") => true,
            Some("close") => false,
            _ => invalid!(portal_status => "Status rekrutmen tidak valid."),
        };
        return save_portal(
            &user,
            "assistant_manager",
            PortalInput {
                open,
                message: form.closed_message,
                batch: form.current_batch.unwrap_or(1),
            },
        )
        .await;
    }
    let Some(id) = form.applicant_id.filter(|id| *id > 0) else {
        invalid!(applicant_id => "Kandidat tidak valid.");
    };
    let exists = db::query!("SELECT id FROM medical_applicants WHERE id={id} AND recruitment_type='assistant_manager'")
        .select_one()
        .await?
        .is_some();
    if !exists {
        laravel::abort!(404);
    }
    if form.delete_ga_candidate_permanently.is_some() {
        return super::candidate_interviews::delete_candidate(
            &user,
            id,
            "Penghapusan permanen melalui formulir kandidat asisten manager",
        )
        .await;
    }
    if form.finish_interview.is_some() {
        let _ = super::candidate_interviews::finish_interview(id, None).await?;
        return Ok(Redirect::to("/dashboard/assistant-manager-candidates").with("status", "Interview diperbarui."));
    }
    let action = form.ai_decision.unwrap_or_default();
    if !matches!(action.as_str(), "proceed" | "reject") {
        invalid!(ai_decision => "Keputusan AI tidak valid.");
    }
    change_stage(id, Decision { action }, "assistant_manager", &user.full_name).await
}

async fn save_portal(user: &UserRh, track: &str, form: PortalInput) -> laravel::Result<Redirect> {
    let open: i16 = if form.open { 1 } else { 0 };
    let message = portal_message(track, form.message.as_deref());
    write_portal(user, track, open, &message, Some(form.batch)).await?;
    Ok(Redirect::to(if track == "medical_candidate" {
        "/dashboard/candidates"
    } else {
        "/dashboard/assistant-manager-candidates"
    })
    .with("status", "Pengaturan rekrutmen disimpan."))
}

async fn write_portal(user: &UserRh, track: &str, open: i16, message: &str, batch: Option<i32>) -> laravel::Result<()> {
    db::transaction(async |tx| {
        db::query!(tx, "LOCK TABLE recruitment_portal_settings IN SHARE ROW EXCLUSIVE MODE")
            .statement()
            .await?;
        let existing = db::query!(tx, "SELECT id FROM recruitment_portal_settings WHERE track={track}")
            .select_one()
            .await?;
        if existing.is_some() {
            db::query!(tx, "UPDATE recruitment_portal_settings SET is_open={open},closed_message={message},current_batch=COALESCE({batch}::integer,current_batch),updated_by_user_id={user.id}::bigint,updated_at=CURRENT_TIMESTAMP WHERE track={track}")
                .statement().await?;
        } else {
            let id = db::query!(tx, "SELECT candidate.id::smallint AS id FROM generate_series(1,255) AS candidate(id) WHERE NOT EXISTS (SELECT 1 FROM recruitment_portal_settings WHERE id=candidate.id) ORDER BY candidate.id LIMIT 1")
                .select_one().await?.or_abort(409)?.try_get::<i16>("id")?;
            let batch = batch.unwrap_or(1);
            db::query!(tx, "INSERT INTO recruitment_portal_settings (id,track,is_open,closed_message,current_batch,updated_by_user_id) VALUES ({id},{track},{open},{message},{batch},{user.id}::bigint)")
                .statement().await?;
        }
        Ok(())
    }).await
}

async fn can_manage_portal(user: &UserRh) -> laravel::Result<bool> {
    use crate::http::middleware::{normalize_division, normalize_role};
    let division: Option<String> = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .and_then(|row| row.try_get::<Option<String>>("division").ok().flatten());
    let division = normalize_division(division.as_deref().unwrap_or_default());
    Ok(
        !matches!(normalize_role(&user.role).as_str(), "staff" | "interviewer & trainer")
            && (user.is_programmer_roxwood() || matches!(division.as_str(), "human resource" | "executive")),
    )
}

async fn authorize_portal(user: &UserRh) -> laravel::Result<()> {
    if !can_manage_portal(user).await? {
        laravel::abort!(403);
    }
    Ok(())
}

fn portal_message(track: &str, message: Option<&str>) -> String {
    let message = message.unwrap_or_default().trim();
    if !message.is_empty() {
        return message.to_owned();
    }
    if track == "assistant_manager" {
        "Pendaftaran Calon Asisten Manager (General Affair) saat ini belum dibuka. Silakan menunggu informasi selanjutnya."
    } else {
        return format!("Pendaftaran Medis {} saat ini belum dibuka. Silakan menunggu informasi selanjutnya.", crate::http::unit_scope::hospital_name());
    }.to_owned()
}

pub(crate) async fn legacy_portal(
    user: &UserRh,
    status: Option<&str>,
    message: Option<&str>,
) -> laravel::Result<Redirect> {
    authorize_portal(user).await?;
    let open: i16 = match status {
        Some("open") => 1,
        Some("close") => 0,
        _ => invalid!(portal_status => "Status rekrutmen tidak valid."),
    };
    if message.is_some_and(|message| message.chars().count() > 1000) {
        invalid!(closed_message => "Pesan penutupan maksimal 1000 karakter.");
    }
    let track = "medical_candidate";
    let message = portal_message(track, message);
    write_portal(user, track, open, &message, None).await?;
    Ok(Redirect::to("/dashboard/candidates").with("status", "Pengaturan rekrutmen disimpan."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct OverrideInput {
    #[validate(required, min_length(3), max_length(1000))]
    pub reason: String,
    #[validate(
        required,
        one_of("trainee", "paramedic", "co_asst", "general_practitioner", "specialist")
    )]
    pub position: String,
    #[validate(min_value(1), max_value(26))]
    pub batch: i32,
    #[validate(required, regex(r"\A[0-9]{4}\z"))]
    pub pin: Password,
}

pub async fn override_medical(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<OverrideInput>,
) -> laravel::Result<Redirect> {
    authorize_candidate_override(&user).await?;
    approve_override(&user, id, &form.reason, &form.position, form.batch, form.pin.as_str()).await
}

async fn approve_override(
    user: &UserRh,
    id: i32,
    reason: &str,
    position: &str,
    batch: i32,
    pin: &str,
) -> laravel::Result<Redirect> {
    use super::candidate_interviews::{copy_candidate_documents, medical_display_name};
    let pin = hash::make(pin).await?;
    let mut copied = Vec::new();
    let changed=db::transaction(async |tx| {
        let row=db::query!(tx,"SELECT d.id,d.linked_user_id,a.ic_name,a.citizen_id,a.ic_phone,a.jenis_kelamin FROM applicant_final_decisions d JOIN medical_applicants a ON a.id=d.applicant_id WHERE a.id={id} AND a.recruitment_type='medical_candidate' AND d.final_result='tidak_lolos' FOR UPDATE OF d,a")
            .select_one().await?;
        let Some(row)=row else {return Ok(false)};
        if row.try_get::<Option<i32>>("linked_user_id")?.is_some() {return Ok(false)}
        let raw_name: String = row.try_get("ic_name")?;
        let base = crate::actions::medical_codes::base_name(&raw_name);
        let name = medical_display_name(&base, position);
        let citizen: Option<String> = row.try_get("citizen_id")?;
        let phone: Option<String> = row.try_get("ic_phone")?;
        let gender: Option<String> = row.try_get("jenis_kelamin")?;
        db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext(lower({name})))").select_one().await?;
        let duplicate = db::query!(tx,"SELECT id FROM user_rh WHERE lower(full_name)=lower({name}) OR ({citizen}::text IS NOT NULL AND citizen_id={citizen}) LIMIT 1").select_one().await?;
        if duplicate.is_some() {return Ok(false);}
        let unit = user.unit_code.as_deref().unwrap_or("roxwood");
        let account = db::query!(tx,"INSERT INTO user_rh (full_name,pin,role,division,unit_code,position,batch,citizen_id,no_hp_ic,jenis_kelamin,is_active,is_verified,tanggal_masuk) VALUES ({name},{pin},'Staff','Medis',{unit},{position},{batch},{citizen},{phone},{gender},1,1,(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) RETURNING id")
            .select_one().await?.unwrap().try_get::<i32>("id")?;
        let code = crate::actions::medical_codes::generate(account, &base, batch);
        db::query!(tx,"UPDATE user_rh SET kode_nomor_induk_rs={code} WHERE id={account}").statement().await?;
        copy_candidate_documents(tx, id, account, &mut copied).await?;
        db::query!(tx,"UPDATE applicant_final_decisions SET final_result='lolos',overridden=1,override_reason={reason},recommended_role='Staff',recommended_division='Medis',recommended_position={position},recommended_batch={batch},linked_user_id={account},decided_by={user.full_name},decided_at=CURRENT_TIMESTAMP,revised_by={user.full_name},revised_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE applicant_id={id}")
            .statement().await?;
        db::query!(tx,"UPDATE medical_applicants SET status='accepted',rejection_stage=NULL WHERE id={id}").statement().await?;
        Ok(true)
    }).await;
    if changed.is_err() {
        if let Ok(disk) = laravel::storage::disk("local") {
            for path in copied {
                let _ = disk.delete(&path).await;
            }
        }
    }
    let changed = changed?;
    if !changed {
        invalid!(reason => "Kandidat tidak dapat diubah atau sudah ditautkan ke akun.");
    }
    Ok(Redirect::to("/dashboard/candidates").with("status", "Hasil kandidat diperbarui."))
}

pub(crate) async fn legacy_override(
    user: &UserRh,
    id: i32,
    target: Option<&str>,
    reason: Option<&str>,
    position: Option<&str>,
    batch: Option<i32>,
) -> laravel::Result<Redirect> {
    use super::candidate_interviews::{cleanup_candidate_files, delete_linked_candidate_account};
    authorize_candidate_override(user).await?;
    let reason = reason.unwrap_or_default().trim();
    if reason.is_empty() || reason.chars().count() > 1000 {
        invalid!(override_reason => "Alasan perubahan wajib diisi, maksimal 1000 karakter.");
    }
    match target {
        Some("lolos") => {
            let Some(position) = position.filter(|p| {
                matches!(
                    *p,
                    "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
                )
            }) else {
                invalid!(recommended_position => "Posisi tidak valid.");
            };
            let Some(batch) = batch.filter(|b| (1..=26).contains(b)) else {
                invalid!(recommended_batch => "Batch harus 1 sampai 26.");
            };
            let pin = temporary_candidate_pin()?;
            let _ = approve_override(user, id, reason, position, batch, &pin).await?;
            Ok(Redirect::to("/dashboard/candidates").with(
                "status",
                format!("Hasil kandidat diperbarui. PIN sementara akun baru {pin}. Sampaikan secara aman kepada pemilik akun."),
            ))
        }
        Some("tidak_lolos") => {
            let paths = db::transaction(async |tx| {
                let decision = db::query!(tx,"SELECT d.linked_user_id FROM applicant_final_decisions d JOIN medical_applicants a ON a.id=d.applicant_id WHERE a.id={id} AND a.recruitment_type='medical_candidate' AND d.final_result='lolos' FOR UPDATE OF d,a")
                    .select_one().await?;
                let Some(decision) = decision else { return Ok(None); };
                let Some(account) = decision.try_get::<Option<i32>>("linked_user_id")? else { return Ok(None); };
                let Some(paths) = delete_linked_candidate_account(tx, account, user.id).await? else { return Ok(None); };
                db::query!(tx,"UPDATE applicant_final_decisions SET final_result='tidak_lolos',overridden=1,override_reason={reason},recommended_role=NULL,recommended_division=NULL,recommended_position=NULL,recommended_batch=NULL,linked_user_id=NULL,decided_by={user.full_name},decided_at=CURRENT_TIMESTAMP,revised_by={user.full_name},revised_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE applicant_id={id}").statement().await?;
                db::query!(tx,"UPDATE medical_applicants SET status='rejected',rejection_stage='interview' WHERE id={id}").statement().await?;
                Ok(Some(paths))
            }).await?;
            let Some(paths) = paths else {
                invalid!(override_reason => "Keputusan tidak dapat diubah atau akun tertaut masih memiliki data terkait.");
            };
            cleanup_candidate_files(paths).await?;
            Ok(Redirect::to("/dashboard/candidates").with("status", "Hasil kandidat diperbarui."))
        }
        _ => invalid!(target_final_result => "Hasil tujuan tidak valid."),
    }
}

fn temporary_candidate_pin() -> laravel::Result<String> {
    loop {
        let mut bytes = [0u8; 2];
        getrandom::fill(&mut bytes).map_err(|_| laravel::Error::msg("PIN sementara tidak dapat dibuat."))?;
        let value = u16::from_le_bytes(bytes);
        if value < 63_000 {
            return Ok((1_000 + value % 9_000).to_string());
        }
    }
}

pub(crate) async fn can_manage_candidate_decisions(user: &UserRh) -> laravel::Result<bool> {
    use crate::http::middleware::{normalize_division, normalize_role};
    let division: Option<String> = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .and_then(|row| row.try_get::<Option<String>>("division").ok().flatten());
    let division = normalize_division(division.as_deref().unwrap_or_default());
    Ok(
        !matches!(normalize_role(&user.role).as_str(), "staff" | "interviewer & trainer")
            && (user.is_programmer_roxwood()
                || matches!(division.as_str(), "human resource" | "human capital" | "executive")),
    )
}

async fn authorize_candidate_override(user: &UserRh) -> laravel::Result<()> {
    if !can_manage_candidate_decisions(user).await? {
        laravel::abort!(403);
    }
    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required, one_of("proceed", "reject", "finish"))]
    pub action: String,
}

pub async fn assistant_decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<Decision>,
) -> laravel::Result<Redirect> {
    authorize(&user)?;
    if form.action == "finish" {
        return finish_for_track(id, "assistant_manager").await;
    }
    change_stage(id, form, "assistant_manager", &user.full_name).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct RejectionOverride {
    #[validate(required, min_length(3), max_length(1000))]
    reason: String,
}

pub async fn override_rejection(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<RejectionOverride>,
) -> laravel::Result<Redirect> {
    legacy_override(&user, id, Some("tidak_lolos"), Some(&form.reason), None, None).await
}

pub async fn medical_decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<Decision>,
) -> laravel::Result<Redirect> {
    authorize(&user)?;
    if form.action == "finish" {
        return finish_for_track(id, "medical_candidate").await;
    }
    change_stage(id, form, "medical_candidate", &user.full_name).await
}

async fn finish_for_track(id: i32, track: &str) -> laravel::Result<Redirect> {
    let exists = db::query!("SELECT id FROM medical_applicants WHERE id={id} AND COALESCE(NULLIF(recruitment_type,''),'medical_candidate')={track}")
        .select_one().await?.is_some();
    if !exists {
        laravel::abort!(404);
    }
    let _ = super::candidate_interviews::finish_interview(id, None).await?;
    Ok(Redirect::to(if track == "assistant_manager" {
        "/dashboard/assistant-manager-candidates"
    } else {
        "/dashboard/candidates"
    })
    .with("status", "Interview selesai dan siap untuk review akhir."))
}

pub(crate) async fn change_stage(id: i32, form: Decision, track: &str, actor: &str) -> laravel::Result<Redirect> {
    let changed = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            "SELECT status FROM medical_applicants WHERE id={id} AND recruitment_type={track} FOR UPDATE"
        )
        .select_one()
        .await?;
        let Some(row) = row else { return Ok(false) };
        let status: Option<String> = row.try_get("status")?;
        let next = match (form.action.as_str(), status.as_deref()) {
            ("proceed", Some("ai_completed")) => "interview",
            ("reject", Some("ai_completed")) => "rejected",
            ("finish", Some("interview")) => {
                let locked = db::query!(
                    tx,
                    "SELECT id FROM applicant_interview_results WHERE applicant_id={id} AND is_locked=1"
                )
                .select_one()
                .await?;
                if locked.is_none() {
                    return Ok(false);
                }
                "final_review"
            }
            _ => return Ok(false),
        };
        let stage = if next == "rejected" { Some("ai") } else { None };
        if next == "rejected" {
            db::query!(
                tx,
                "INSERT INTO applicant_final_decisions (applicant_id,system_result,final_result,overridden,decided_by) VALUES ({id},'tidak_lolos','tidak_lolos',0,{actor})"
            ).statement().await?;
        }
        db::query!(
            tx,
            "UPDATE medical_applicants SET status={next},rejection_stage={stage} WHERE id={id}"
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await?;
    if !changed {
        invalid!(action => "Tahap kandidat belum memenuhi syarat untuk tindakan ini.");
    }
    Ok(Redirect::to(if track == "medical_candidate" {
        "/dashboard/candidates"
    } else {
        "/dashboard/assistant-manager-candidates"
    })
    .with("status", "Tahap kandidat diperbarui."))
}

#[cfg(test)]
mod tests {
    use super::{combined_score, export_assessment, export_decision_label, export_status_label};

    #[test]
    fn export_labels_follow_source_for_empty_and_unrecognized_values() {
        assert_eq!(export_status_label(Some("ai_completed")), "Menunggu");
        assert_eq!(export_status_label(Some("pending")), "Pending");
        assert_eq!(export_status_label(Some("ai_test")), "Ai Test");
        assert_eq!(export_status_label(None), "-");
        assert_eq!(
            export_decision_label(Some("  NOT_RECOMMENDED ")),
            "Tidak Direkomendasikan"
        );
        assert_eq!(export_decision_label(Some("tidak_lolos")), "Tidak Lolos");
        assert_eq!(export_decision_label(Some("consider")), "Consider");
        assert_eq!(export_decision_label(Some("custom_result")), "Custom Result");
        assert_eq!(export_decision_label(None), "-");
    }

    #[test]
    fn export_recalculates_answers_and_falls_back_when_unavailable() {
        assert!(export_assessment(false, None, 100, "ya", "-", "").is_none());
        assert!(export_assessment(false, Some("{}"), 100, "ya", "-", "").is_none());
        assert!(export_assessment(false, Some("invalid"), 100, "ya", "-", "").is_none());
        let result = export_assessment(false, Some(r#"{"1":"ya","2":"tidak"}"#), 100, "ya", "-", "").unwrap();
        assert!(!result.scores.is_empty());
        assert!(result.total > 0.0);
    }

    #[test]
    fn export_preserves_answer_order_for_source_pattern_detection() {
        let yes: Vec<_> = (1..=30)
            .filter(|id| id % 5 != 0)
            .map(|id| format!(r#""{id}":"ya""#))
            .collect();
        let no: Vec<_> = (5..=30).step_by(5).map(|id| format!(r#""{id}":"tidak""#)).collect();
        let grouped = format!("{{{}}}", [yes, no].concat().join(","));
        let result = export_assessment(false, Some(&grouped), 600, "ya", "-", "").unwrap();
        assert!(result.bias.iter().any(|flag| flag == "pattern_answering"));
        assert_eq!(result.total, 45.61);
        assert_eq!(result.decision, "not_recommended");
        let alternating = (1..=30)
            .map(|id| format!(r#""{id}":"{}""#, if id % 5 == 0 { "tidak" } else { "ya" }))
            .collect::<Vec<_>>()
            .join(",");
        let result = export_assessment(false, Some(&format!("{{{alternating}}}")), 600, "ya", "-", "").unwrap();
        assert!(!result.bias.iter().any(|flag| flag == "pattern_answering"));
        assert_eq!(result.total, 51.61);
    }

    #[test]
    fn combined_score_matches_source_weights() {
        assert_eq!(combined_score(Some(53.0), Some("76.5"), Some("85%")), Some(70.3));
        assert_eq!(combined_score(Some(53.0), None, Some("85")), None);
        assert_eq!(combined_score(Some(53.0), Some("76.5"), None), None);
    }
}
