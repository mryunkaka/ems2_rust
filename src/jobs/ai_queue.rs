use laravel::db;
use laravel::queue::{Attempt, Next, middleware};
use laravel::time::ToSpan;
use serde_json::Value;

use super::{
    ai_connection_test::TestAiConnection,
    birthday_messages::SendBirthdayMessage,
    interview_questions::PrepareInterview,
    medical_record_validation::ValidateMedicalRecord,
    roxy_response::GenerateRoxyResponse,
    training_groups::{GenerateGroupIdentities, GenerateTrainingGroups},
    work_anniversaries::GenerateWorkAnniversary,
};

#[middleware]
pub async fn wait_for_turn(attempt: &Attempt, next: Next, request_id: i64) -> laravel::Result<()> {
    let waiting: bool = db::query!(
        r#"SELECT EXISTS (
        SELECT 1 FROM system_ai_request_queue q WHERE q.id={request_id} AND q.status='queued'
        AND (q.id <> (SELECT id FROM system_ai_request_queue WHERE status='queued'
            AND job_type IN ('roxy_chat','ai_connection_test','candidate_interview_prepare','medical_record_validation',
              'training_group_identity','training_group_generate','work_anniversary_generate','birthday_message')
            ORDER BY queued_at,id LIMIT 1)
          OR (SELECT count(*) FROM system_ai_request_queue WHERE status='running')
            >= greatest(1,coalesce((SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1),1)))
    ) AS waiting"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("waiting")?;
    if waiting {
        attempt.release(5.seconds());
        return Ok(());
    }
    next.run().await
}

pub async fn recover_deferred() -> laravel::Result<usize> {
    db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,lease_expires_at=NULL,error_message='Pemrosesan melewati batas waktu. Silakan coba lagi.' WHERE job_type IN ('birthday_message','work_anniversary_generate') AND status='running' AND lease_expires_at<CURRENT_TIMESTAMP")
        .statement().await?;
    let rows = db::query!(r#"WITH candidates AS (
        SELECT q.id FROM system_ai_request_queue q WHERE q.status='queued'
        AND q.job_type IN ('roxy_chat','ai_connection_test','candidate_interview_prepare','medical_record_validation',
          'training_group_identity','training_group_generate','work_anniversary_generate','birthday_message')
        AND coalesce((q.references_json::jsonb->>'last_dispatch_at')::timestamptz,q.queued_at)<CURRENT_TIMESTAMP - INTERVAL '10 seconds'
        AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.payload::jsonb->'data'->>'request_id'=q.id::text)
        ORDER BY q.queued_at,q.id LIMIT 100 FOR UPDATE OF q SKIP LOCKED
    ) UPDATE system_ai_request_queue q
      SET references_json=jsonb_set(q.references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text
      FROM candidates c WHERE q.id=c.id AND q.status='queued'
      RETURNING q.id,q.job_type,q.requester_id,q.references_json"#).select().await?;
    let mut count = 0;
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let kind: String = row.try_get("job_type")?;
        let actor: i32 = row.try_get("requester_id")?;
        let raw: String = row.try_get("references_json")?;
        let refs: Value = serde_json::from_str(&raw).unwrap_or_default();
        let number = |key: &str| {
            refs[key]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .filter(|n| *n > 0)
        };
        let result = match kind.as_str() {
            "roxy_chat" => Some(
                GenerateRoxyResponse { request_id: id }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
            ),
            "ai_connection_test" => Some(
                TestAiConnection { request_id: id }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
            ),
            "medical_record_validation" => match number("record_id") {
                Some(record_id) => Some(
                    ValidateMedicalRecord {
                        request_id: id,
                        record_id,
                        actor_id: actor,
                    }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
                ),
                None => None,
            },
            "candidate_interview_prepare" => match number("applicant_id") {
                Some(applicant_id) => Some(
                    PrepareInterview {
                        request_id: id,
                        applicant_id,
                        interviewer_id: actor,
                    }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
                ),
                None => None,
            },
            "training_group_generate" => Some(
                GenerateTrainingGroups { request_id: id }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
            ),
            "training_group_identity" => {
                let unit = refs["unit"].as_str().filter(|unit| matches!(*unit, "roxwood" | "alta"));
                let batch = number("batch").filter(|n| (1..=26).contains(n));
                let groups = refs["groups"]
                    .as_array()
                    .and_then(|items| {
                        items
                            .iter()
                            .map(|item| item.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0))
                            .collect::<Option<Vec<_>>>()
                    })
                    .filter(|groups| !groups.is_empty());
                match (unit, batch, groups) {
                    (Some(unit), Some(batch), Some(groups)) => Some(
                        GenerateGroupIdentities {
                            request_id: id,
                            actor,
                            unit: unit.to_owned(),
                            batch,
                            groups,
                        }
                        .dispatch()
                        .on_queue("interviews")
                        .await,
                    ),
                    _ => None,
                }
            }
            "work_anniversary_generate" => match (number("user_id"), number("year")) {
                (Some(user_id), Some(year)) => Some(
                    GenerateWorkAnniversary {
                        request_id: id,
                        user_id,
                        year,
                    }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
                ),
                _ => None,
            },
            "birthday_message" => match (number("user_id"), refs["date_key"].as_str()) {
                (Some(user_id), Some(date_key)) => Some(
                    SendBirthdayMessage {
                        request_id: id,
                        user_id,
                        date_key: date_key.to_owned(),
                    }
                    .dispatch()
                    .on_queue("interviews")
                    .await,
                ),
                _ => None,
            },
            _ => None,
        };
        match result {
            Some(Ok(_)) => count += 1,
            Some(Err(_)) => (),
            None => {
                db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Referensi pekerjaan tidak valid.' WHERE id={id} AND status='queued'").statement().await?;
            }
        }
    }
    Ok(count)
}
