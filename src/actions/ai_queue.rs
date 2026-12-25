use laravel::db;

pub struct Claim {
    pub requester_id: i32,
    pub references: String,
}

pub async fn claim(
    request_id: i64,
    kind: &str,
    lease_seconds: i32,
    expected_actor: Option<i32>,
    reference: Option<(&str, String)>,
) -> laravel::Result<Option<Claim>> {
    let connection = db::default_connection()?;
    claim_on(&connection, request_id, kind, lease_seconds, expected_actor, reference).await
}

pub async fn claim_on(
    connection: &db::AnyConnection,
    request_id: i64,
    kind: &str,
    lease_seconds: i32,
    expected_actor: Option<i32>,
    reference: Option<(&str, String)>,
) -> laravel::Result<Option<Claim>> {
    let key = reference.as_ref().map(|(key, _)| *key);
    let value = reference.as_ref().map(|(_, value)| value.as_str());
    connection.transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(875321907)").statement().await?;
        let row = db::query!(tx, r#"UPDATE system_ai_request_queue q
            SET status='running',started_at=CURRENT_TIMESTAMP,
                lease_expires_at=CURRENT_TIMESTAMP+make_interval(secs => {lease_seconds})
            WHERE q.id={request_id} AND q.job_type={kind} AND q.status='queued'
              AND ({expected_actor}::integer IS NULL OR q.requester_id={expected_actor})
              AND ({key}::text IS NULL OR q.references_json::jsonb->>{key}::text={value})
              AND q.id=(SELECT id FROM system_ai_request_queue WHERE status='queued'
                AND job_type IN ('roxy_chat','ai_connection_test','candidate_interview_prepare',
                  'medical_record_validation','training_group_identity','training_group_generate',
                  'work_anniversary_generate','birthday_message')
                ORDER BY queued_at,id LIMIT 1)
              AND (SELECT count(*) FROM system_ai_request_queue WHERE status='running')
                < greatest(1,coalesce((SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1),1))
            RETURNING q.requester_id,q.references_json"#)
            .select_one().await?;
        row.map(|row| Ok(Claim {
            requester_id: row.try_get("requester_id")?,
            references: row.try_get("references_json")?,
        })).transpose()
    }).await
}
