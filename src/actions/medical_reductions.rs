use laravel::db::{self, AnyTransaction};

pub async fn sync_requests(
    tx: &mut AnyTransaction<'_>,
    record: i32,
    doctor: i32,
    assistants: &[i32],
    operation: &str,
    actor: i32,
) -> laravel::Result<()> {
    let tier = if operation == "major" { "major" } else { "minor" };
    let mut team = vec![(doctor, format!("dpjp_{tier}"))];
    for assistant in assistants {
        team.retain(|(id, _)| id != assistant);
        team.push((*assistant, format!("assistant_{tier}")));
    }
    let pending = db::query!(
        tx,
        r#"SELECT id,subject_user_id,reduction_type FROM disciplinary_point_reduction_requests
        WHERE medical_record_id = {record} AND status = 'pending' FOR UPDATE"#
    )
    .select()
    .await?;
    for row in pending {
        let id: i64 = row.try_get("id")?;
        let subject: i32 = row.try_get("subject_user_id")?;
        let kind: String = row.try_get("reduction_type")?;
        if !team.iter().any(|(u, k)| *u == subject && *k == kind) {
            db::query!(
                tx,
                r#"UPDATE disciplinary_point_reduction_requests SET status = 'rejected',
                reviewed_by = {actor}, reviewed_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                review_notes = 'Tim rekam medis berubah.', updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
                WHERE id = {id}"#
            )
            .statement()
            .await?;
        }
    }
    for (subject, kind) in team {
        create_request(tx, record, subject, &kind).await?;
    }
    Ok(())
}

pub async fn backfill_for_subject(tx: &mut AnyTransaction<'_>, subject: i32) -> laravel::Result<()> {
    let records = db::query!(tx, r#"SELECT r.id,r.operasi_type,
        (EXISTS(SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id AND a.assistant_user_id={subject})
          OR (coalesce(r.assistant_id={subject},false) AND NOT EXISTS(
            SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id))) AS assistant
        FROM medical_records r WHERE r.visibility_scope='standard' AND
          (r.doctor_id={subject} OR r.assistant_id={subject} OR EXISTS(
            SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id AND a.assistant_user_id={subject}))
        ORDER BY r.id"#).select().await?;
    for row in records {
        let record: i32 = row.try_get("id")?;
        let operation: String = row.try_get("operasi_type")?;
        let assistant: bool = row.try_get("assistant")?;
        let kind = match (assistant, operation.as_str()) {
            (true, "major") => "assistant_major",
            (true, _) => "assistant_minor",
            (false, "major") => "dpjp_major",
            (false, _) => "dpjp_minor",
        };
        let doctor_matches = if assistant {
            true
        } else {
            db::query!(
                tx,
                "SELECT id FROM medical_records WHERE id={record} AND doctor_id={subject}"
            )
            .select_one()
            .await?
            .is_some()
        };
        if doctor_matches {
            create_request(tx, record, subject, kind).await?;
        }
    }
    Ok(())
}

pub async fn create_for_record(tx: &mut AnyTransaction<'_>, record: i32) -> laravel::Result<()> {
    let Some(row) = db::query!(
        tx,
        r#"SELECT coalesce(r.doctor_id, source_dpjp.id) AS doctor_id,
        r.assistant_id,r.operasi_type
        FROM medical_records r
        LEFT JOIN LATERAL (
            SELECT u.id
            FROM jsonb_array_elements(CASE jsonb_typeof(r.remote_dpjp_json::jsonb)
                WHEN 'array' THEN r.remote_dpjp_json::jsonb
                WHEN 'object' THEN jsonb_build_array(r.remote_dpjp_json::jsonb)
                ELSE '[]'::jsonb END) person
            JOIN user_rh u ON upper(trim(u.citizen_id))=upper(trim(coalesce(
                person->>'staff_id',person->>'citizen_id',person->>'kode_medis','')))
                AND lower(coalesce(u.unit_code,'roxwood'))=lower(coalesce(r.source_hospital,'roxwood'))
            WHERE r.source_provider='medical_center'
            ORDER BY u.id LIMIT 1
        ) source_dpjp ON true
        WHERE r.id={record} AND r.visibility_scope='standard'"#
    )
    .select_one()
    .await?
    else {
        return Ok(());
    };
    let doctor: Option<i32> = row.try_get("doctor_id")?;
    let fallback: Option<i32> = row.try_get("assistant_id")?;
    let major = row.try_get::<String>("operasi_type")? == "major";
    if let Some(doctor) = doctor {
        db::query!(
            tx,
            "UPDATE medical_records SET doctor_id=coalesce(doctor_id,{doctor}) WHERE id={record} AND doctor_id IS NULL"
        )
        .statement()
        .await?;
    }
    let assistants = db::query!(tx, "SELECT assistant_user_id FROM medical_record_assistants WHERE medical_record_id={record} ORDER BY sort_order,id")
        .select().await?;
    if let Some(doctor) = doctor {
        create_request(tx, record, doctor, if major { "dpjp_major" } else { "dpjp_minor" }).await?;
    }
    let mut ids = Vec::new();
    for assistant in assistants {
        ids.push(assistant.try_get::<i32>("assistant_user_id")?);
    }
    if ids.is_empty() {
        ids.extend(fallback);
    }
    for assistant in ids {
        create_request(
            tx,
            record,
            assistant,
            if major { "assistant_major" } else { "assistant_minor" },
        )
        .await?;
    }
    Ok(())
}

async fn create_request(tx: &mut AnyTransaction<'_>, record: i32, subject: i32, kind: &str) -> laravel::Result<()> {
    let default_points = match kind {
        "dpjp_major" => 8,
        "dpjp_minor" => 6,
        "assistant_major" => 4,
        _ => 2,
    };
    let role = if kind.starts_with("dpjp") { "DPJP" } else { "Asisten" };
    db::query!(tx, r#"INSERT INTO disciplinary_point_reduction_requests
        (subject_user_id,medical_record_id,related_case_id,reduction_type,reduction_points,activity_date,notes,submitted_by)
        SELECT {subject},r.id,c.id,{kind},greatest(0,coalesce(
          (SELECT reduction_points FROM disciplinary_medical_reduction_settings WHERE reduction_type={kind}),{default_points})),
          coalesce(r.created_at::date,(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date),
          'Otomatis dari rekam medis ' || coalesce(nullif(trim(r.record_code),''),'#' || r.id::text)
            || ' | Pasien: ' || trim(r.patient_name) || ' | Peran: ' || {role},{subject}
        FROM medical_records r JOIN disciplinary_cases c ON c.subject_user_id={subject}
          JOIN user_rh u ON u.id=c.subject_user_id
        WHERE r.id={record} AND r.visibility_scope='standard' AND u.is_active=1
        AND COALESCE((SELECT SUM(total_points) FROM disciplinary_cases WHERE subject_user_id={subject}),0)
            + COALESCE((SELECT SUM(new_points-old_points) FROM disciplinary_case_point_adjustments WHERE subject_user_id={subject}),0)
            > COALESCE((SELECT SUM(reduction_points) FROM disciplinary_point_reductions WHERE subject_user_id={subject}),0)
        ORDER BY c.case_date DESC,c.id DESC LIMIT 1
        ON CONFLICT (medical_record_id,subject_user_id,reduction_type) DO NOTHING"#).statement().await?;
    Ok(())
}

pub async fn cancel_pending(tx: &mut AnyTransaction<'_>, record: i32, actor: i32) -> laravel::Result<()> {
    db::query!(
        tx,
        r#"UPDATE disciplinary_point_reduction_requests SET status = 'rejected',
        reviewed_by = {actor}, reviewed_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
        review_notes = 'Rekam medis dihapus.', updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
        WHERE medical_record_id = {record} AND status = 'pending'"#
    )
    .statement()
    .await?;
    Ok(())
}
