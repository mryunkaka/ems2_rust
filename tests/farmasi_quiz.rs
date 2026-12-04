use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn farmasi_test_app() -> Application {
    let database_url = std::env::var("FARMASI_TEST_DATABASE_URL")
        .expect("FARMASI_TEST_DATABASE_URL must use the isolated synthetic quiz database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_farmasi_test"),
        "quiz fixtures may only use loopback ems2_farmasi_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user() -> User {
    User {
        id: 42,
        full_name: "Synthetic Quiz Medic".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_quiz_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS farmasi_quiz_weekly_history, farmasi_quiz_weekly_scores, farmasi_quiz_session_questions, farmasi_quiz_sessions, farmasi_quiz_questions")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_quiz_questions (id INT UNSIGNED NOT NULL PRIMARY KEY, question_code VARCHAR(32) NOT NULL, category VARCHAR(100) NOT NULL, prompt TEXT NOT NULL, option_a TEXT NOT NULL, option_b TEXT NOT NULL, option_c TEXT NOT NULL, option_d TEXT NOT NULL, option_e TEXT NOT NULL, correct_option CHAR(1) NOT NULL, explanation TEXT NOT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_quiz_sessions (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, session_key VARCHAR(64) NOT NULL UNIQUE, user_id INT NOT NULL, display_name VARCHAR(190) NOT NULL, week_start DATE NOT NULL, generated_at DATETIME NOT NULL, expires_at DATETIME NOT NULL, completed_at DATETIME NULL, total_questions INT NOT NULL DEFAULT 10, score_correct INT NOT NULL DEFAULT 0, score_wrong INT NOT NULL DEFAULT 0, points INT NOT NULL DEFAULT 0, pass_status ENUM('pending','passed','failed') NOT NULL DEFAULT 'pending')")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_quiz_session_questions (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, session_id BIGINT UNSIGNED NOT NULL, question_id INT UNSIGNED NOT NULL, question_order INT NOT NULL, prompt TEXT NOT NULL, category VARCHAR(100) NOT NULL, option_a TEXT NOT NULL, option_b TEXT NOT NULL, option_c TEXT NOT NULL, option_d TEXT NOT NULL, option_e TEXT NOT NULL, correct_option CHAR(1) NOT NULL, explanation TEXT NOT NULL, selected_option CHAR(1) NULL, is_correct TINYINT(1) NULL, answered_at DATETIME NULL, UNIQUE KEY uniq_session_order (session_id, question_order))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_quiz_weekly_scores (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, week_start DATE NOT NULL, user_id INT NOT NULL, display_name VARCHAR(190) NOT NULL, points INT NOT NULL DEFAULT 0, correct_answers INT NOT NULL DEFAULT 0, wrong_answers INT NOT NULL DEFAULT 0, completed_sessions INT NOT NULL DEFAULT 0, passed_sessions INT NOT NULL DEFAULT 0, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE KEY uniq_week_user (week_start, user_id))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_quiz_weekly_history (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, season_label VARCHAR(120) NOT NULL, week_start DATE NOT NULL UNIQUE, week_end DATE NOT NULL, winner_user_id INT NOT NULL, winner_name VARCHAR(190) NOT NULL, points INT NOT NULL DEFAULT 0, correct_answers INT NOT NULL DEFAULT 0, wrong_answers INT NOT NULL DEFAULT 0, completed_sessions INT NOT NULL DEFAULT 0, passed_sessions INT NOT NULL DEFAULT 0, finalized_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;

    for id in 1..=12_i64 {
        let question_code = format!("SYN-{id:03}");
        let prompt = format!("Synthetic quiz question {id}");
        let option_a = format!("Synthetic correct answer {id}");
        let option_b = format!("Synthetic wrong answer B {id}");
        let option_c = format!("Synthetic wrong answer C {id}");
        let option_d = format!("Synthetic wrong answer D {id}");
        let option_e = format!("Synthetic wrong answer E {id}");
        let explanation = format!("Synthetic explanation {id}");
        laravel::db::query!("INSERT INTO farmasi_quiz_questions (id, question_code, category, prompt, option_a, option_b, option_c, option_d, option_e, correct_option, explanation, is_active) VALUES ({id}, {question_code}, 'Synthetic', {prompt}, {option_a}, {option_b}, {option_c}, {option_d}, {option_e}, 'a', {explanation}, 1)")
            .insert()
            .await?;
    }
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn quiz_state_creates_a_private_ten_question_session_and_answers_finalize_weekly_score(
    app: Application,
) -> laravel::Result<()> {
    create_quiz_tables().await?;

    let response = app.get("/actions/get_farmasi_quiz_state.php").acting_as(&user()).await;
    response.assert_ok();
    let initial = response.json();
    assert_eq!(initial["success"], true);
    assert_eq!(initial["data"]["has_active_session"], true);
    assert_eq!(initial["data"]["ranking"].as_array().unwrap().len(), 0);
    let session = &initial["data"]["session"];
    assert_eq!(session["questions"].as_array().unwrap().len(), 10);
    assert!(
        session["questions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|question| question["correct_option"] == "")
    );

    let session_id = session["id"].as_i64().unwrap();
    #[derive(laravel::db::FromRow)]
    struct QuestionAnswer {
        id: i64,
        correct_option: String,
    }
    let questions: Vec<QuestionAnswer> = laravel::db::query!(
        "SELECT id, correct_option FROM farmasi_quiz_session_questions WHERE session_id = {session_id} ORDER BY question_order"
    )
    .select_as()
    .await?;
    assert_eq!(questions.len(), 10);

    for question in questions {
        let response = app
            .post("/actions/submit_farmasi_quiz_answer.php")
            .acting_as(&user())
            .json(json!({
                "session_question_id": question.id,
                "selected_option": question.correct_option,
            }))
            .await;
        response.assert_ok();
        assert_eq!(response.json()["success"], true);
    }

    let completed: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_quiz_sessions WHERE id = {session_id} AND completed_at IS NOT NULL AND score_correct = 10 AND score_wrong = 0 AND pass_status = 'passed'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(completed, 1);
    let weekly_score: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_quiz_weekly_scores WHERE user_id = 42 AND points = 10 AND correct_answers = 10 AND wrong_answers = 0 AND completed_sessions = 1 AND passed_sessions = 1"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(weekly_score, 1);

    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn quiz_routes_require_an_authenticated_user(app: Application) {
    app.get("/actions/get_farmasi_quiz_state.php")
        .await
        .assert_redirect_contains("/auth/login.php");
}

#[laravel::test(app = farmasi_test_app)]
async fn finishing_early_closes_the_slot_and_counts_unanswered_questions_as_wrong(
    app: Application,
) -> laravel::Result<()> {
    create_quiz_tables().await?;
    app.get("/actions/get_farmasi_quiz_state.php")
        .acting_as(&user())
        .await
        .assert_ok();

    let response = app
        .post("/actions/finish_farmasi_quiz_session.php")
        .acting_as(&user())
        .await;
    response.assert_ok();
    let payload = response.json()["data"].clone();
    assert_eq!(response.json()["success"], true);
    assert_eq!(payload["summary"]["ended_early"], true);
    assert_eq!(payload["summary"]["answered_count"], 0);
    assert_eq!(payload["summary"]["wrong_count"], 10);
    assert_eq!(payload["summary"]["pass_status"], "failed");

    let score: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_quiz_weekly_scores WHERE user_id = 42 AND points = 0 AND wrong_answers = 10 AND completed_sessions = 1 AND passed_sessions = 0"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(score, 1);
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn prior_week_winner_finalization_preserves_tie_breaks_and_is_idempotent(
    app: Application,
) -> laravel::Result<()> {
    create_quiz_tables().await?;
    laravel::db::query!("INSERT INTO farmasi_quiz_weekly_scores (week_start, user_id, display_name, points, correct_answers, wrong_answers, completed_sessions, passed_sessions, updated_at) VALUES ('2020-01-06', 43, 'Synthetic Winner A', 20, 18, 2, 3, 2, '2020-01-12 08:00:00'), ('2020-01-06', 44, 'Synthetic Winner B', 20, 19, 3, 3, 2, '2020-01-12 08:00:00')")
        .insert()
        .await?;

    for _ in 0..2 {
        app.get("/actions/get_farmasi_quiz_state.php")
            .acting_as(&user())
            .await
            .assert_ok();
    }
    let winner: Option<(i64, String, i32, i32, i32)> = laravel::db::query!(
        "SELECT winner_user_id, winner_name, points, correct_answers, wrong_answers FROM farmasi_quiz_weekly_history WHERE week_start = '2020-01-06'"
    )
    .select_one_as()
    .await?;
    assert_eq!(winner, Some((44, "Synthetic Winner B".to_owned(), 20, 19, 3)));
    let history_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_quiz_weekly_history WHERE week_start = '2020-01-06'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(history_count, 1);
    Ok(())
}
