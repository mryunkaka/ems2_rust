use laravel::db;
use laravel::queue::{Queueable, job};

use crate::http::handlers::roxy_chat;

#[derive(Queueable)]
pub struct GenerateRoxyResponse {
    pub request_id: i64,
}

pub async fn recover_queue() -> laravel::Result<usize> {
    db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,lease_expires_at=NULL,error_message='Pemrosesan melewati batas waktu. Silakan kirim ulang.' WHERE job_type='roxy_chat' AND status='running' AND lease_expires_at<CURRENT_TIMESTAMP")
        .statement().await?;
    let rows = db::query!(r#"WITH candidates AS (
        SELECT q.id FROM system_ai_request_queue q WHERE q.job_type='roxy_chat' AND q.status='queued'
        AND COALESCE((q.references_json::jsonb->>'last_dispatch_at')::timestamptz,q.queued_at)<CURRENT_TIMESTAMP - INTERVAL '2 minutes'
        AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.payload::jsonb->>'job'='roxy.generate-response'
            AND j.payload::jsonb->'data'->>'request_id'=q.id::text)
        ORDER BY q.queued_at,q.id LIMIT 10 FOR UPDATE OF q SKIP LOCKED
    ) UPDATE system_ai_request_queue q SET references_json=jsonb_set(q.references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text
      FROM candidates c WHERE q.id=c.id AND q.status='queued' RETURNING q.id"#)
        .select().await?;
    let mut dispatched = 0;
    for row in rows {
        let request_id: i64 = row.try_get("id")?;
        if (GenerateRoxyResponse { request_id })
            .dispatch()
            .on_queue("interviews")
            .await
            .is_ok()
        {
            dispatched += 1;
        }
    }
    Ok(dispatched)
}

#[job(name = "roxy.generate-response", retry_for = 1.days(), max_errors = 3)]
impl GenerateRoxyResponse {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let request = self.request_id;
        let claimed = crate::actions::ai_queue::claim(request, "roxy_chat", 180, None, None).await?;
        let Some(claimed) = claimed else {
            return Ok(());
        };
        let result = self.process(claimed.requester_id, claimed.references).await;
        if result.is_ok() {
            db::query!("UPDATE system_ai_request_queue SET status='completed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL WHERE id={request} AND status='running'").statement().await?;
        } else {
            db::query!("UPDATE system_ai_request_queue SET status='failed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL,error_message='Roxy gagal memproses pesan. Silakan kirim ulang jika masih diperlukan.' WHERE id={request} AND status='running'").statement().await?;
        }
        Ok(())
    }
}

impl GenerateRoxyResponse {
    async fn process(&self, user_id: i32, references: String) -> laravel::Result<()> {
        let refs: serde_json::Value = serde_json::from_str(&references).unwrap_or_default();
        let conversation = refs["conversation_id"].as_i64().unwrap_or_default() as i32;
        let question = refs["message_id"]
            .as_i64()
            .or_else(|| refs["user_message_id"].as_i64())
            .and_then(|id| i32::try_from(id).ok())
            .unwrap_or_default();
        let unit = refs["unit_code"].as_str().unwrap_or_default().to_owned();
        let row = db::query!("SELECT m.content FROM bot_messages m JOIN bot_conversations c ON c.id=m.conversation_id JOIN user_rh u ON u.id=c.user_id WHERE c.id={conversation} AND c.user_id={user_id} AND c.unit_code={unit} AND c.status='active' AND m.id={question} AND m.user_id={user_id} AND m.sender='user' AND u.is_active=1 AND u.is_verified=1 AND coalesce(u.unit_code,'roxwood')={unit}")
            .select_one().await?;
        let Some(row) = row else {
            laravel::validation::invalid!(message => "Percakapan atau akun tidak tersedia.");
        };
        roxy_chat::process_response(user_id as u64, unit, conversation, question, row.try_get("content")?).await
    }
}
