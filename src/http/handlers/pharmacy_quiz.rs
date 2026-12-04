use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct SubmitQuizAnswer {
    #[validate(required, min_value(1))]
    session_question_id: i64,
    #[validate(required, min_length(1), max_length(1))]
    selected_option: String,
}

pub async fn state(Authenticated(user): Authenticated<User>) -> Response {
    match crate::pharmacy::quiz::state(user.id, &user.full_name).await {
        Ok(state) => success(state),
        Err(_) => failure("Gagal memuat kuis farmasi."),
    }
}

pub async fn submit(Authenticated(user): Authenticated<User>, input: ValidRequest<SubmitQuizAnswer>) -> Response {
    let (input, _) = input.into_parts();
    match crate::pharmacy::quiz::submit_answer(user.id, input.session_question_id, &input.selected_option).await {
        Ok(result) => success(result),
        Err(_) => failure("Gagal menyimpan jawaban kuis."),
    }
}

pub async fn finish(Authenticated(user): Authenticated<User>) -> Response {
    match crate::pharmacy::quiz::finish_session(user.id).await {
        Ok(result) => success(result),
        Err(_) => failure("Gagal mengakhiri kuis."),
    }
}

fn success(data: Value) -> Response {
    Json(json!({"success": true, "data": data})).into_response()
}

fn failure(message: &str) -> Response {
    Json(json!({"success": false, "error": message}))
        .into_response()
        .with_status(503)
}
