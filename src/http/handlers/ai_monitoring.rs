use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Params;
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
struct Usage {
    id: i64,
    date: String,
    user: Option<String>,
    model: String,
    feature: String,
    input: Option<i32>,
    output: Option<i32>,
    total: Option<i32>,
    estimated: bool,
    input_estimated: bool,
    output_estimated: bool,
    success: bool,
    latency: Option<i32>,
    status: Option<i32>,
}
fn append_text(value: &serde_json::Value, output: &mut String) {
    match value {
        serde_json::Value::String(s) => output.push_str(s),
        serde_json::Value::Array(items) => {
            for item in items {
                append_text(item, output);
            }
        }
        serde_json::Value::Object(obj) => {
            for field in ["content", "text", "parts", "messages", "message", "choices", "delta"] {
                if let Some(item) = obj.get(field) {
                    append_text(item, output);
                }
            }
        }
        _ => {}
    }
}

#[derive(Default)]
struct Payload {
    usage: serde_json::Value,
    prompt: String,
    answer: String,
}

impl Payload {
    fn read(raw: &str) -> Self {
        let mut result = Self::default();
        let mut accept = |event: serde_json::Value| {
            for key in ["usage", "usageMetadata"] {
                if event[key].as_object().is_some_and(|v| !v.is_empty()) {
                    result.usage = event[key].clone();
                }
            }
            append_text(&event["messages"], &mut result.prompt);
            append_text(&event["contents"], &mut result.prompt);
            append_text(&event["choices"], &mut result.answer);
            append_text(&event["candidates"], &mut result.answer);
        };
        let text = raw.trim().trim_end_matches("data: [DONE]").trim();
        if let Ok(event) = serde_json::from_str(text) {
            accept(event);
        } else {
            for line in text.lines().filter_map(|l| l.trim().strip_prefix("data:")) {
                if let Ok(event) = serde_json::from_str(line) {
                    accept(event);
                }
            }
        }
        if result.answer.is_empty() && text.contains("\"choices\"") && !text.contains("\"error\"") {
            result.answer.push_str(text);
        }
        result
    }
}

fn estimate(text: &str) -> Option<i32> {
    let len = text.trim().chars().count();
    (len > 0).then(|| len.div_ceil(4) as i32)
}

impl Usage {
    fn complete(&mut self, request: &str, response: &str) {
        let request = Payload::read(request);
        let response = Payload::read(response);
        let tokens = |keys: &[&str]| {
            [&request.usage, &response.usage].into_iter().find_map(|usage| {
                keys.iter().find_map(|key| {
                    let n = &usage[*key];
                    n.as_i64()
                        .or_else(|| n.as_str()?.parse().ok())
                        .map(|v| v.clamp(0, i32::MAX as i64) as i32)
                })
            })
        };
        self.input = self
            .input
            .or_else(|| tokens(&["prompt_tokens", "input_tokens", "promptTokenCount", "inputTokenCount"]));
        self.output = self.output.or_else(|| {
            tokens(&[
                "completion_tokens",
                "output_tokens",
                "candidatesTokenCount",
                "completionTokenCount",
            ])
        });
        if self.input.is_none() {
            self.input = estimate(&request.prompt).or_else(|| estimate(&response.prompt));
            self.input_estimated = self.input.is_some();
        }
        if self.output.is_none() {
            self.output = estimate(&response.answer);
            self.output_estimated = self.output.is_some();
        }
        self.estimated |= self.input_estimated || self.output_estimated;
        self.total = self
            .total
            .or_else(|| tokens(&["total_tokens", "totalTokenCount"]))
            .or_else(|| self.input?.checked_add(self.output?));
    }
}

pub async fn usage(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let logs = db::query!(
        r#"SELECT l.id,l.created_at::text AS date,u.full_name,l.model_name,l.feature_key,l.prompt_tokens,
        l.response_tokens,l.total_tokens,l.usage_estimated,l.success_flag,l.latency_ms,l.http_status,
        CASE WHEN l.prompt_tokens IS NULL OR l.response_tokens IS NULL OR l.total_tokens IS NULL THEN l.request_payload END AS request,
        CASE WHEN l.prompt_tokens IS NULL OR l.response_tokens IS NULL OR l.total_tokens IS NULL THEN l.response_payload END AS response
        FROM system_ai_request_logs l JOIN user_rh u ON u.id=l.created_by
        WHERE lower(COALESCE(u.unit_code,'roxwood'))=lower({unit}) ORDER BY l.created_at DESC,l.id DESC"#
    ).select().await?.into_iter().map(|r| -> laravel::Result<Usage> {
        let estimated = r.try_get::<i16>("usage_estimated")? == 1;
        let mut item = Usage {
            id:r.try_get("id")?,date:r.try_get("date")?,user:r.try_get("full_name")?,model:r.try_get("model_name")?,
            feature:r.try_get("feature_key")?,input:r.try_get("prompt_tokens")?,output:r.try_get("response_tokens")?,
            total:r.try_get("total_tokens")?,estimated,input_estimated:estimated,output_estimated:estimated,
            success:r.try_get::<i16>("success_flag")?==1,latency:r.try_get("latency_ms")?,status:r.try_get("http_status")?,
        };
        if item.input.is_none() || item.output.is_none() || item.total.is_none() {
            item.complete(r.try_get::<Option<String>>("request")?.as_deref().unwrap_or_default(),
                r.try_get::<Option<String>>("response")?.as_deref().unwrap_or_default());
        }
        Ok(item)
    }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("AiMonitoring", props! {kind => "usage",logs}))
}

#[derive(Serialize)]
struct Conversation {
    medic_id: i32,
    id: i32,
    user: String,
    title: Option<String>,
    date: Option<String>,
    count: i64,
}
#[derive(Serialize)]
struct Message {
    id: i32,
    sender: String,
    content: String,
    date: String,
}
pub async fn conversations(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    render(&user, None).await
}
pub async fn conversation(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Page> {
    render(&user, Some(id)).await
}
async fn render(user: &UserRh, selected: Option<i32>) -> laravel::Result<Page> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let can_review = super::roxy_corrections::can_review(user);
    let corrections = super::roxy_corrections::list(&unit, true).await?;
    let conversations=db::query!("SELECT c.id,c.user_id AS medic_id,u.full_name,c.title,c.last_message_at::text AS date,(SELECT count(*) FROM bot_messages m WHERE m.conversation_id=c.id AND m.user_id=c.user_id) AS count FROM bot_conversations c JOIN user_rh u ON u.id=c.user_id WHERE lower(c.unit_code)=lower({unit}) ORDER BY u.full_name,c.last_message_at DESC NULLS LAST,c.id DESC")
        .select().await?.into_iter().map(|r| -> laravel::Result<Conversation> {
            Ok(Conversation{medic_id:r.try_get("medic_id")?,id:r.try_get("id")?,user:r.try_get("full_name")?,title:r.try_get("title")?,date:r.try_get("date")?,count:r.try_get("count")?})
        }).collect::<laravel::Result<Vec<_>>>()?;
    let mut messages = Vec::new();
    if let Some(id) = selected {
        if !conversations.iter().any(|c| c.id == id) {
            laravel::abort!(404);
        }
        messages=db::query!("SELECT m.id,m.sender,m.content,m.created_at::text AS date FROM bot_messages m JOIN bot_conversations c ON c.id=m.conversation_id AND c.user_id=m.user_id WHERE c.id={id} AND lower(c.unit_code)=lower({unit}) ORDER BY m.id")
            .select().await?.into_iter().map(|r| -> laravel::Result<Message> {
                Ok(Message{id:r.try_get("id")?,sender:r.try_get("sender")?,content:r.try_get("content")?,date:r.try_get("date")?})
            }).collect::<laravel::Result<Vec<_>>>()?;
    }
    Ok(inertia::render(
        "AiMonitoring",
        props! {kind => "conversations",conversations,selected,messages,corrections,can_review},
    ))
}
