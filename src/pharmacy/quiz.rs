use laravel::db;
use laravel::prelude::*;
use laravel::time::ToSpan;
use serde::Serialize;
use serde_json::{Value, json};

const QUESTION_COUNT: usize = 10;
const PASS_MINIMUM: i32 = 7;

#[derive(Clone)]
struct Slot {
    code: &'static str,
    label: &'static str,
    start: String,
    end: String,
    expires: String,
    now: String,
    start_iso: String,
    expires_iso: String,
    next_available_iso: String,
    week_start: String,
    week_start_iso: String,
    week_end_iso: String,
    season_label: String,
    schedule_text: &'static str,
}

#[derive(laravel::db::FromRow)]
struct Question {
    prompt: String,
    option_a: String,
    option_b: String,
    option_c: String,
    option_d: String,
    option_e: String,
    correct_option: String,
    explanation: String,
    category: String,
}

#[derive(laravel::db::FromRow)]
struct QuestionId {
    id: i64,
}

#[derive(laravel::db::FromRow)]
struct Session {
    id: i64,
    session_key: String,
    user_id: i64,
    display_name: String,
    week_start: String,
    generated_at: String,
    expires_at: String,
    completed_at: Option<String>,
    total_questions: i32,
    score_correct: i32,
    score_wrong: i32,
    points: i32,
    pass_status: String,
}

#[derive(laravel::db::FromRow, Serialize)]
struct SessionQuestion {
    session_question_id: i64,
    question_id: i64,
    question_order: i32,
    prompt: String,
    category: String,
    option_a: String,
    option_b: String,
    option_c: String,
    option_d: String,
    option_e: String,
    correct_option: String,
    selected_option: Option<String>,
    is_correct: Option<bool>,
    answered_at: Option<String>,
    explanation: String,
}

#[derive(laravel::db::FromRow, Serialize)]
struct Score {
    user_id: i64,
    display_name: String,
    points: i32,
    correct_answers: i32,
    wrong_answers: i32,
    completed_sessions: i32,
    passed_sessions: i32,
}

#[derive(laravel::db::FromRow, Serialize)]
struct History {
    season_label: String,
    week_start: String,
    week_end: String,
    winner_user_id: i64,
    winner_name: String,
    points: i32,
    correct_answers: i32,
    wrong_answers: i32,
    finalized_at: String,
}

pub async fn state(user_id: i64, display_name: &str) -> laravel::Result<Value> {
    ensure_schema().await?;
    let slot = current_slot()?;
    finalize_previous_weeks(&slot.week_start).await?;

    match find_slot_session(user_id, &slot).await? {
        Some(session) => {
            ensure_session_expiry(session, &slot).await?;
        }
        None => {
            create_session(user_id, display_name, &slot).await?;
        }
    }
    state_payload(user_id, &slot).await
}

pub async fn finalize_expired_weeks() -> laravel::Result<()> {
    ensure_schema().await?;
    let slot = current_slot()?;
    finalize_previous_weeks(&slot.week_start).await
}

pub async fn submit_answer(user_id: i64, question_id: i64, selected_option: &str) -> laravel::Result<Value> {
    ensure_schema().await?;
    let option = selected_option.trim().to_ascii_lowercase();
    if question_id <= 0 || !matches!(option.as_str(), "a" | "b" | "c" | "d" | "e") {
        return Err(laravel::Error::msg("Data jawaban quiz tidak valid."));
    }

    let slot = current_slot()?;
    finalize_previous_weeks(&slot.week_start).await?;
    let session = find_slot_session(user_id, &slot)
        .await?
        .filter(|session| session.completed_at.is_none())
        .ok_or_else(|| laravel::Error::msg("Sesi quiz tidak aktif. Silakan muat ulang quiz."))?;

    let connection = db::default_connection()?;
    let session_id = session.id;
    let answered_at = current_slot()?.now;
    let result = connection
        .transaction(async |tx| {
            let question = db::query!(
                tx,
                "SELECT id AS session_question_id, question_id, question_order, prompt, category, option_a, option_b, option_c, option_d, option_e, correct_option, selected_option, is_correct, DATE_FORMAT(answered_at, '%Y-%m-%d %H:%i:%s') AS answered_at, explanation FROM farmasi_quiz_session_questions WHERE id = {question_id} AND session_id = {session_id} LIMIT 1 FOR UPDATE"
            )
            .select_one_as::<SessionQuestion>()
            .await?
            .ok_or_else(|| laravel::Error::msg("Soal quiz tidak ditemukan pada sesi aktif."))?;
            let already_answered = question.selected_option.is_some();
            let chosen = question.selected_option.as_deref().unwrap_or(&option).to_owned();
            let correct = chosen.eq_ignore_ascii_case(&question.correct_option);

            if !already_answered {
                db::query!(
                    tx,
                    "UPDATE farmasi_quiz_session_questions SET selected_option = {option}, is_correct = {correct}, answered_at = {answered_at} WHERE id = {question_id} AND session_id = {session_id}"
                )
                .update()
                .await?;
            }

            let pending: i64 = db::query!(
                tx,
                "SELECT COUNT(*) AS total FROM farmasi_quiz_session_questions WHERE session_id = {session_id} AND selected_option IS NULL"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            let summary = if pending == 0 {
                Some(finalize_session(tx, &session).await?)
            } else {
                None
            };
            Ok(json!({
                "selected_option": chosen,
                "correct_option": question.correct_option,
                "is_correct": correct,
                "explanation": question.explanation,
                "completed": summary.is_some(),
                "summary": summary,
            }))
        })
        .await?;

    let updated_state = state_payload(user_id, &slot).await?;
    let mut result = result;
    result["state"] = updated_state;
    Ok(result)
}

pub async fn finish_session(user_id: i64) -> laravel::Result<Value> {
    ensure_schema().await?;
    let slot = current_slot()?;
    finalize_previous_weeks(&slot.week_start).await?;
    let session = find_slot_session(user_id, &slot)
        .await?
        .filter(|session| session.completed_at.is_none())
        .ok_or_else(|| laravel::Error::msg("Sesi quiz tidak aktif. Silakan muat ulang quiz."))?;
    let session_id = session.id;

    let connection = db::default_connection()?;
    let summary = connection
        .transaction(async |tx| {
            let aggregate = db::query!(
                tx,
                "SELECT COUNT(*) AS total_questions, COALESCE(SUM(selected_option IS NOT NULL), 0) AS answered_count, COALESCE(SUM(is_correct = 1), 0) AS correct_count FROM farmasi_quiz_session_questions WHERE session_id = {session_id} FOR UPDATE"
            )
            .select_one_as::<QuizAggregate>()
            .await?
            .unwrap_or_default();
            let total = aggregate.total_questions;
            let answered = aggregate.answered_count;
            let correct = aggregate.correct_count;
            let wrong = (total - correct).max(0);
            let pass_status = if correct >= PASS_MINIMUM { "passed" } else { "failed" };
            let finalized = finalize_session_with_counts(tx, &session, total, answered, correct, wrong).await?;
            Ok(json!({
                "total_questions": total,
                "answered_count": answered,
                "correct_count": correct,
                "wrong_count": wrong,
                "pass_status": pass_status,
                "did_finalize": finalized,
                "ended_early": answered < total,
            }))
        })
        .await?;

    Ok(json!({
        "completed": true,
        "summary": summary,
        "state": state_payload(user_id, &slot).await?,
    }))
}

#[derive(Default, laravel::db::FromRow)]
struct QuizAggregate {
    total_questions: i32,
    answered_count: i32,
    correct_count: i32,
}

async fn state_payload(user_id: i64, slot: &Slot) -> laravel::Result<Value> {
    let session = find_slot_session(user_id, slot).await?;
    let active = session.as_ref().filter(|session| session.completed_at.is_none());
    let week_start = slot.week_start.clone();
    let ranking_rows: Vec<Score> = db::query!(
        "SELECT user_id, display_name, points, correct_answers, wrong_answers, completed_sessions, passed_sessions FROM farmasi_quiz_weekly_scores WHERE week_start = {week_start} ORDER BY points DESC, correct_answers DESC, wrong_answers ASC, updated_at ASC, user_id ASC LIMIT 10"
    )
    .select_as()
    .await?;
    let ranking = ranking_rows
        .into_iter()
        .enumerate()
        .map(|(index, score)| {
            json!({
                "rank": index + 1,
                "user_id": score.user_id,
                "display_name": score.display_name,
                "points": score.points,
                "correct_answers": score.correct_answers,
                "wrong_answers": score.wrong_answers,
                "completed_sessions": score.completed_sessions,
                "passed_sessions": score.passed_sessions,
            })
        })
        .collect::<Vec<_>>();
    let history: Vec<History> = db::query!(
        "SELECT season_label, DATE_FORMAT(week_start, '%Y-%m-%d') AS week_start, DATE_FORMAT(week_end, '%Y-%m-%d') AS week_end, winner_user_id, winner_name, points, correct_answers, wrong_answers, DATE_FORMAT(finalized_at, '%Y-%m-%d %H:%i:%s') AS finalized_at FROM farmasi_quiz_weekly_history ORDER BY week_start DESC, id DESC LIMIT 8"
    )
    .select_as()
    .await?;
    let personal: Option<Score> = db::query!(
        "SELECT user_id, display_name, points, correct_answers, wrong_answers, completed_sessions, passed_sessions FROM farmasi_quiz_weekly_scores WHERE week_start = {week_start} AND user_id = {user_id} LIMIT 1"
    )
    .select_one_as()
    .await?;
    let personal = personal.unwrap_or(Score {
        user_id,
        display_name: String::new(),
        points: 0,
        correct_answers: 0,
        wrong_answers: 0,
        completed_sessions: 0,
        passed_sessions: 0,
    });

    let Some(active) = active else {
        let last_summary = session.as_ref().map(summary_payload);
        return Ok(json!({
            "has_active_session": false,
            "session": null,
            "cooldown": {"active": session.is_some(), "next_available_at": slot.next_available_iso, "last_summary": last_summary},
            "slot": slot_payload(slot),
            "ranking": ranking,
            "history": history,
            "personal": personal,
            "week": {"start": slot.week_start_iso, "end": slot.week_end_iso, "label": slot.season_label},
        }));
    };

    let session_id = active.id;
    let questions: Vec<SessionQuestion> = db::query!(
        "SELECT id AS session_question_id, question_id, question_order, prompt, category, option_a, option_b, option_c, option_d, option_e, IF(selected_option IS NULL, '', correct_option) AS correct_option, selected_option, is_correct, DATE_FORMAT(answered_at, '%Y-%m-%d %H:%i:%s') AS answered_at, explanation FROM farmasi_quiz_session_questions WHERE session_id = {session_id} ORDER BY question_order ASC, id ASC"
    )
    .select_as()
    .await?;
    let answered = questions
        .iter()
        .filter(|question| question.selected_option.is_some())
        .count() as i32;
    let correct = questions
        .iter()
        .filter(|question| question.is_correct == Some(true))
        .count() as i32;
    let active_index = questions
        .iter()
        .position(|question| question.selected_option.is_none())
        .unwrap_or_else(|| questions.len().saturating_sub(1));
    let session_payload = json!({
        "id": active.id,
        "key": active.session_key,
        "generated_at": active.generated_at,
        "expires_at": slot.expires_iso,
        "completed_at": active.completed_at,
        "total_questions": active.total_questions,
        "answered_count": answered,
        "correct_count": correct,
        "wrong_count": (answered - correct).max(0),
        "pass_minimum": PASS_MINIMUM,
        "active_index": active_index,
        "questions": questions,
    });

    Ok(json!({
        "has_active_session": true,
        "session": session_payload,
        "cooldown": {"active": true, "next_available_at": slot.next_available_iso, "last_summary": null},
        "slot": slot_payload(slot),
        "ranking": ranking,
        "history": history,
        "personal": personal,
        "week": {"start": slot.week_start_iso, "end": slot.week_end_iso, "label": slot.season_label},
    }))
}

fn summary_payload(session: &Session) -> Value {
    json!({
        "generated_at": session.generated_at,
        "expires_at": session.expires_at,
        "completed_at": session.completed_at,
        "score_correct": session.score_correct,
        "score_wrong": session.score_wrong,
        "points": session.points,
        "pass_status": session.pass_status,
    })
}

fn slot_payload(slot: &Slot) -> Value {
    json!({
        "code": slot.code,
        "label": slot.label,
        "start": slot.start_iso,
        "expires_at": slot.expires_iso,
        "next_available_at": slot.next_available_iso,
        "schedule_text": slot.schedule_text,
    })
}

async fn ensure_schema() -> laravel::Result<()> {
    let table_count: i64 = db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME IN ('farmasi_quiz_questions','farmasi_quiz_sessions','farmasi_quiz_session_questions','farmasi_quiz_weekly_scores','farmasi_quiz_weekly_history')"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if table_count != 5 {
        return Err(laravel::Error::msg("Tabel kuis farmasi belum tersedia."));
    }
    Ok(())
}

async fn find_slot_session(user_id: i64, slot: &Slot) -> laravel::Result<Option<Session>> {
    let week_start = slot.week_start.clone();
    let slot_start = slot.start.clone();
    let slot_end = slot.end.clone();
    db::query!(
        "SELECT id, session_key, user_id, display_name, DATE_FORMAT(week_start, '%Y-%m-%d') AS week_start, DATE_FORMAT(generated_at, '%Y-%m-%d %H:%i:%s') AS generated_at, DATE_FORMAT(expires_at, '%Y-%m-%d %H:%i:%s') AS expires_at, DATE_FORMAT(completed_at, '%Y-%m-%d %H:%i:%s') AS completed_at, total_questions, score_correct, score_wrong, points, pass_status FROM farmasi_quiz_sessions WHERE user_id = {user_id} AND week_start = {week_start} AND generated_at >= {slot_start} AND generated_at < {slot_end} ORDER BY generated_at DESC, id DESC LIMIT 1"
    )
    .select_one_as()
    .await
}

async fn ensure_session_expiry(mut session: Session, slot: &Slot) -> laravel::Result<Session> {
    if session.expires_at != slot.expires {
        let id = session.id;
        let expires_at = slot.expires.clone();
        db::query!("UPDATE farmasi_quiz_sessions SET expires_at = {expires_at} WHERE id = {id}")
            .update()
            .await?;
        session.expires_at = slot.expires.clone();
    }
    Ok(session)
}

async fn create_session(user_id: i64, display_name: &str, slot: &Slot) -> laravel::Result<()> {
    let all_ids = db::query!("SELECT id FROM farmasi_quiz_questions WHERE is_active = 1 ORDER BY id ASC")
        .select_as::<QuestionId>()
        .await?
        .into_iter()
        .map(|question| question.id)
        .collect::<Vec<_>>();
    if all_ids.len() < QUESTION_COUNT {
        return Err(laravel::Error::msg(
            "Bank soal kuis farmasi belum mencapai 10 soal aktif.",
        ));
    }

    let week_start = slot.week_start.clone();
    let now = slot.start.clone();
    let active_other = db::query!(
        "SELECT DISTINCT sq.question_id AS id FROM farmasi_quiz_session_questions sq INNER JOIN farmasi_quiz_sessions s ON s.id = sq.session_id WHERE s.user_id <> {user_id} AND s.week_start = {week_start} AND s.completed_at IS NULL AND s.expires_at > {now}"
    )
    .select_as::<QuestionId>()
    .await?
    .into_iter()
    .map(|question| question.id)
    .collect::<Vec<_>>();
    let used_by_user = db::query!(
        "SELECT DISTINCT sq.question_id AS id FROM farmasi_quiz_session_questions sq INNER JOIN farmasi_quiz_sessions s ON s.id = sq.session_id WHERE s.user_id = {user_id} AND s.week_start = {week_start}"
    )
    .select_as::<QuestionId>()
    .await?
    .into_iter()
    .map(|question| question.id)
    .collect::<Vec<_>>();
    let selected_ids = select_question_ids(&all_ids, &active_other, &used_by_user)?;
    let mut key_bytes = [0_u8; 18];
    getrandom::fill(&mut key_bytes).map_err(|_| laravel::Error::msg("Tidak dapat membuat sesi kuis."))?;
    let session_key = key_bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let generated_at = slot.now.clone();
    let expires_at = slot.expires.clone();
    let display_name = if display_name.trim().is_empty() {
        "Medis"
    } else {
        display_name.trim()
    };
    let week_start = slot.week_start.clone();
    let total = QUESTION_COUNT as i32;
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            db::query!(
                tx,
                "INSERT INTO farmasi_quiz_sessions (session_key, user_id, display_name, week_start, generated_at, expires_at, total_questions) VALUES ({session_key}, {user_id}, {display_name}, {week_start}, {generated_at}, {expires_at}, {total})"
            )
            .insert()
            .await?;
            let session_id: i64 = db::query!(tx, "SELECT LAST_INSERT_ID() AS id").scalar().await?.unwrap_or_default();
            for (index, question_id) in selected_ids.iter().enumerate() {
                let question = db::query!(
                    tx,
                    "SELECT id, prompt, option_a, option_b, option_c, option_d, option_e, correct_option, explanation, category FROM farmasi_quiz_questions WHERE id = {question_id} AND is_active = 1 LIMIT 1"
                )
                .select_one_as::<Question>()
                .await?
                .ok_or_else(|| laravel::Error::msg("Soal kuis tidak tersedia."))?;
                let question = shuffle_options(question)?;
                let question_order = index as i32 + 1;
                let prompt = question.prompt;
                let option_a = question.option_a;
                let option_b = question.option_b;
                let option_c = question.option_c;
                let option_d = question.option_d;
                let option_e = question.option_e;
                let correct_option = question.correct_option;
                let explanation = question.explanation;
                let category = question.category;
                db::query!(
                    tx,
                    "INSERT INTO farmasi_quiz_session_questions (session_id, question_id, question_order, prompt, option_a, option_b, option_c, option_d, option_e, correct_option, explanation, category) VALUES ({session_id}, {question_id}, {question_order}, {prompt}, {option_a}, {option_b}, {option_c}, {option_d}, {option_e}, {correct_option}, {explanation}, {category})"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await
}

async fn finalize_previous_weeks(current_week: &str) -> laravel::Result<()> {
    let weeks = db::query!(
        "SELECT DISTINCT DATE_FORMAT(week_start, '%Y-%m-%d') AS week_start FROM farmasi_quiz_weekly_scores WHERE week_start < {current_week} AND points > 0 AND week_start IS NOT NULL ORDER BY week_start ASC"
    )
    .select_as::<WeekStart>()
    .await?;
    for week in weeks {
        let week_start = week.week_start;
        let winner = db::query!(
            "SELECT user_id, display_name, points, correct_answers, wrong_answers, completed_sessions, passed_sessions FROM farmasi_quiz_weekly_scores WHERE week_start = {week_start} ORDER BY points DESC, correct_answers DESC, wrong_answers ASC, updated_at ASC, user_id ASC LIMIT 1"
        )
        .select_one_as::<Score>()
        .await?;
        let Some(winner) = winner else { continue };
        let already_recorded: i64 =
            db::query!("SELECT COUNT(*) AS total FROM farmasi_quiz_weekly_history WHERE week_start = {week_start}")
                .scalar()
                .await?
                .unwrap_or_default();
        if already_recorded > 0 {
            continue;
        }
        let week_end = add_days_to_date(&week_start, 6)?;
        let season_label = season_label(&week_start, &week_end);
        let winner_user_id = winner.user_id;
        let winner_name = winner.display_name;
        let points = winner.points;
        let correct_answers = winner.correct_answers;
        let wrong_answers = winner.wrong_answers;
        let completed_sessions = winner.completed_sessions;
        let passed_sessions = winner.passed_sessions;
        let finalized_at = current_slot()?.now;
        db::query!(
            "INSERT IGNORE INTO farmasi_quiz_weekly_history (week_start, week_end, season_label, winner_user_id, winner_name, points, correct_answers, wrong_answers, completed_sessions, passed_sessions, finalized_at) VALUES ({week_start}, {week_end}, {season_label}, {winner_user_id}, {winner_name}, {points}, {correct_answers}, {wrong_answers}, {completed_sessions}, {passed_sessions}, {finalized_at})"
        )
        .insert()
        .await?;
    }
    Ok(())
}

#[derive(laravel::db::FromRow)]
struct WeekStart {
    week_start: String,
}

async fn finalize_session(tx: &mut laravel::db::AnyTransaction<'_>, session: &Session) -> laravel::Result<Value> {
    let session_id = session.id;
    let aggregate = db::query!(
        tx,
        "SELECT COUNT(*) AS total_questions, COALESCE(SUM(selected_option IS NOT NULL), 0) AS answered_count, COALESCE(SUM(is_correct = 1), 0) AS correct_count, COALESCE(SUM(is_correct = 0), 0) AS wrong_count FROM farmasi_quiz_session_questions WHERE session_id = {session_id}"
    )
    .select_one_as::<QuizFinalizeAggregate>()
    .await?
    .unwrap_or_default();
    if aggregate.total_questions <= 0 || aggregate.answered_count < aggregate.total_questions {
        return Err(laravel::Error::msg("Sesi kuis belum selesai dijawab."));
    }
    let finalized = finalize_session_with_counts(
        tx,
        session,
        aggregate.total_questions,
        aggregate.answered_count,
        aggregate.correct_count,
        aggregate.wrong_count,
    )
    .await?;
    Ok(json!({
        "total_questions": aggregate.total_questions,
        "answered_count": aggregate.answered_count,
        "correct_count": aggregate.correct_count,
        "wrong_count": aggregate.wrong_count,
        "pass_status": if aggregate.correct_count >= PASS_MINIMUM {"passed"} else {"failed"},
        "did_finalize": finalized,
    }))
}

#[derive(Default, laravel::db::FromRow)]
struct QuizFinalizeAggregate {
    total_questions: i32,
    answered_count: i32,
    correct_count: i32,
    wrong_count: i32,
}

async fn finalize_session_with_counts(
    tx: &mut laravel::db::AnyTransaction<'_>,
    session: &Session,
    total: i32,
    answered: i32,
    correct: i32,
    wrong: i32,
) -> laravel::Result<bool> {
    let session_id = session.id;
    let pass_status = if correct >= PASS_MINIMUM { "passed" } else { "failed" };
    let points = correct;
    let finalized_at = current_slot()?.now;
    let updated = db::query!(
        tx,
        "UPDATE farmasi_quiz_sessions SET completed_at = {finalized_at}, score_correct = {correct}, score_wrong = {wrong}, points = {points}, pass_status = {pass_status} WHERE id = {session_id} AND completed_at IS NULL"
    )
    .update()
    .await?;
    if updated > 0 {
        let week_start = &session.week_start;
        let user_id = session.user_id;
        let display_name = session.display_name.trim();
        let display_name = if display_name.is_empty() { "Medis" } else { display_name };
        let passed = i32::from(pass_status == "passed");
        db::query!(
            tx,
            "INSERT INTO farmasi_quiz_weekly_scores (week_start, user_id, display_name, points, correct_answers, wrong_answers, completed_sessions, passed_sessions) VALUES ({week_start}, {user_id}, {display_name}, {points}, {correct}, {wrong}, 1, {passed}) ON DUPLICATE KEY UPDATE display_name = VALUES(display_name), points = points + VALUES(points), correct_answers = correct_answers + VALUES(correct_answers), wrong_answers = wrong_answers + VALUES(wrong_answers), completed_sessions = completed_sessions + 1, passed_sessions = passed_sessions + VALUES(passed_sessions), updated_at = {finalized_at}"
        )
        .insert()
        .await?;
    }
    let _ = (total, answered);
    Ok(updated > 0)
}

fn current_slot() -> laravel::Result<Slot> {
    let now = laravel::now()
        .in_tz("Asia/Jakarta")
        .map_err(|_| laravel::Error::msg("Zona waktu tidak tersedia."))?;
    slot_for(now)
}

fn slot_for(now: laravel::time::ZonedDateTime) -> laravel::Result<Slot> {
    let hour = now.format("%H").parse::<u8>().unwrap_or_default();
    let date = now.format("%Y-%m-%d");
    let (code, label, start, end, reference) = if hour >= 18 {
        (
            "evening",
            "Sesi Sore",
            format!("{date} 18:00:00"),
            format!("{} 06:00:00", now.plus(1.days()).format("%Y-%m-%d")),
            now.clone(),
        )
    } else if hour >= 6 {
        (
            "morning",
            "Sesi Pagi",
            format!("{date} 06:00:00"),
            format!("{date} 18:00:00"),
            now.clone(),
        )
    } else {
        (
            "evening",
            "Sesi Sore",
            format!("{} 18:00:00", now.minus(1.days()).format("%Y-%m-%d")),
            format!("{date} 06:00:00"),
            now.minus(1.days()),
        )
    };
    let expires = subtract_second(&end)?;
    let weekday = reference.format("%u").parse::<i64>().unwrap_or(1).clamp(1, 7);
    let monday = reference.minus((weekday - 1).days());
    let sunday = monday.plus(6.days());
    let week_start = monday.format("%Y-%m-%d");
    let week_end = sunday.format("%Y-%m-%d");
    let season_label = format!(
        "Season {} ({} - {})",
        monday.format("%G-W%V"),
        monday.format("%d %b %Y"),
        sunday.format("%d %b %Y")
    );
    Ok(Slot {
        code,
        label,
        start: start.clone(),
        end: end.clone(),
        expires: expires.clone(),
        now: now.format("%Y-%m-%d %H:%M:%S"),
        start_iso: local_iso(&start),
        expires_iso: local_iso(&expires),
        next_available_iso: local_iso(&end),
        week_start_iso: format!("{}T00:00:00+07:00", week_start),
        week_end_iso: format!("{}T23:59:59+07:00", week_end),
        week_start,
        season_label,
        schedule_text: "Slot quiz tersedia setiap hari pada 06:00 dan 18:00 WIB.",
    })
}

fn local_iso(value: &str) -> String {
    format!("{}+07:00", value.replace(' ', "T"))
}

fn subtract_second(datetime: &str) -> laravel::Result<String> {
    let (date, time) = datetime
        .split_once(' ')
        .ok_or_else(|| laravel::Error::msg("Waktu sesi tidak valid."))?;
    let hour = time
        .get(0..2)
        .and_then(|value| value.parse::<u8>().ok())
        .unwrap_or_default();
    let minute = time
        .get(3..5)
        .and_then(|value| value.parse::<u8>().ok())
        .unwrap_or_default();
    if hour == 0 && minute == 0 {
        return Ok(format!("{} 23:59:59", add_days_to_date(date, -1)?));
    }
    if minute == 0 {
        return Ok(format!("{date} {:02}:59:59", hour - 1));
    }
    Ok(format!("{date} {hour:02}:{:02}:59", minute - 1))
}

fn add_days_to_date(date: &str, days: i64) -> laravel::Result<String> {
    let date: laravel::time::civil::Date = date
        .parse()
        .map_err(|_| laravel::Error::msg("Tanggal minggu tidak valid."))?;
    Ok(if days >= 0 {
        date.plus(days.days())
    } else {
        date.minus((-days).days())
    }
    .to_string())
}

fn season_label(week_start: &str, week_end: &str) -> String {
    let iso_week = week_start
        .parse::<laravel::time::civil::Date>()
        .ok()
        .map(|date| date.format("%G-W%V"))
        .unwrap_or_else(|| week_start.to_owned());
    let format_date = |value: &str| {
        value
            .parse::<laravel::time::civil::Date>()
            .ok()
            .map(|date| date.format("%d %b %Y"))
            .unwrap_or_else(|| value.to_owned())
    };
    format!(
        "Season {iso_week} ({} - {})",
        format_date(week_start),
        format_date(week_end)
    )
}

fn select_question_ids(all: &[i64], active_other: &[i64], used_by_user: &[i64]) -> laravel::Result<Vec<i64>> {
    let groups = [
        all.iter()
            .copied()
            .filter(|id| !active_other.contains(id) && !used_by_user.contains(id))
            .collect::<Vec<_>>(),
        all.iter().copied().filter(|id| !active_other.contains(id)).collect(),
        all.iter().copied().filter(|id| !used_by_user.contains(id)).collect(),
        all.to_vec(),
    ];
    let mut candidates = groups
        .into_iter()
        .find(|group| group.len() >= QUESTION_COUNT)
        .unwrap_or_else(|| all.to_vec());
    shuffle(&mut candidates)?;
    candidates.truncate(QUESTION_COUNT);
    Ok(candidates)
}

fn shuffle<T>(items: &mut [T]) -> laravel::Result<()> {
    for index in (1..items.len()).rev() {
        let mut bytes = [0_u8; 8];
        getrandom::fill(&mut bytes).map_err(|_| laravel::Error::msg("Randomisasi soal tidak tersedia."))?;
        let target = u64::from_le_bytes(bytes) as usize % (index + 1);
        items.swap(index, target);
    }
    Ok(())
}

fn shuffle_options(mut question: Question) -> laravel::Result<Question> {
    let correct = question.correct_option.to_ascii_lowercase();
    let mut options = vec![
        (question.option_a.clone(), correct == "a"),
        (question.option_b.clone(), correct == "b"),
        (question.option_c.clone(), correct == "c"),
        (question.option_d.clone(), correct == "d"),
        (question.option_e.clone(), correct == "e"),
    ];
    if !matches!(correct.as_str(), "a" | "b" | "c" | "d" | "e") {
        return Err(laravel::Error::msg("Kunci jawaban soal tidak valid."));
    }
    shuffle(&mut options)?;
    question.correct_option = char::from(
        b'a' + options
            .iter()
            .position(|(_, is_correct)| *is_correct)
            .unwrap_or_default() as u8,
    )
    .to_string();
    question.option_a = options.remove(0).0;
    question.option_b = options.remove(0).0;
    question.option_c = options.remove(0).0;
    question.option_d = options.remove(0).0;
    question.option_e = options.remove(0).0;
    Ok(question)
}

#[cfg(test)]
mod tests {
    use super::{QUESTION_COUNT, add_days_to_date, select_question_ids, slot_for, subtract_second};

    #[test]
    fn slot_date_math_handles_week_and_midnight_boundaries() {
        assert_eq!(add_days_to_date("2026-01-01", -1).unwrap(), "2025-12-31");
        assert_eq!(add_days_to_date("2026-12-31", 6).unwrap(), "2027-01-06");
        assert_eq!(subtract_second("2026-12-05 06:00:00").unwrap(), "2026-12-05 05:59:59");
        assert_eq!(subtract_second("2026-01-01 00:00:00").unwrap(), "2025-12-31 23:59:59");
    }

    #[test]
    fn quiz_slot_and_week_change_at_the_monday_morning_boundary_in_jakarta() {
        let sunday_evening = "2026-01-04T19:00:00+07:00[Asia/Jakarta]"
            .parse::<laravel::time::ZonedDateTime>()
            .unwrap();
        let sunday = slot_for(sunday_evening).unwrap();
        assert_eq!(sunday.code, "evening");
        assert_eq!(sunday.week_start, "2025-12-29");

        let monday_early = "2026-01-05T00:30:00+07:00[Asia/Jakarta]"
            .parse::<laravel::time::ZonedDateTime>()
            .unwrap();
        let early = slot_for(monday_early).unwrap();
        assert_eq!(early.code, "evening");
        assert_eq!(early.start, "2026-01-04 18:00:00");
        assert_eq!(early.week_start, "2025-12-29");

        let monday_morning = "2026-01-05T06:30:00+07:00[Asia/Jakarta]"
            .parse::<laravel::time::ZonedDateTime>()
            .unwrap();
        let morning = slot_for(monday_morning).unwrap();
        assert_eq!(morning.code, "morning");
        assert_eq!(morning.start, "2026-01-05 06:00:00");
        assert_eq!(morning.week_start, "2026-01-05");
    }

    #[test]
    fn question_selection_uses_fallback_groups_and_caps_at_ten() {
        let all = (1..=12).collect::<Vec<_>>();
        let selected = select_question_ids(&all, &(1..=12).collect::<Vec<_>>(), &(1..=12).collect::<Vec<_>>()).unwrap();
        assert_eq!(selected.len(), QUESTION_COUNT);
        assert!(selected.iter().all(|id| all.contains(id)));
    }
}
