use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use crate::models::UserRh;

#[laravel::query]
pub struct GroupFilters {
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::query]
pub struct GroupExportFilters {
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    #[validate(one_of("text", "excel"))]
    format: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct GenerateGroups {
    #[validate(required, min_value(1), max_value(26))]
    batch: i32,
    #[validate(required, min_value(1), max_value(20))]
    group_size: i32,
    #[validate(max_items(100))]
    mentor_ids: Vec<i32>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CloseGroups {
    #[validate(required, min_value(1), max_value(26))]
    batch: i32,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: Option<String>,
    online: bool,
    mentor: bool,
}
#[derive(Serialize)]
struct GroupMember {
    name: String,
    role: String,
    position: Option<String>,
    gender: Option<String>,
    assignment_source: Option<String>,
}
#[derive(Serialize)]
struct Group {
    id: i32,
    code: String,
    name: String,
    philosophy: Option<String>,
    target_member_count: i32,
    members: Vec<GroupMember>,
}

#[derive(Deserialize, Serialize)]
struct SourceMember {
    name: String,
    position: String,
    online: bool,
}

#[derive(Deserialize, Serialize)]
struct SourceBatchData {
    registered: i64,
    online: i64,
    managers_online: i64,
    members: Vec<SourceMember>,
}

#[derive(Serialize)]
struct SourceBatch {
    captured_at: String,
    data: SourceBatchData,
}

pub(crate) async fn selected_unit(user: &UserRh, requested: Option<&str>) -> laravel::Result<(String, bool)> {
    let id = user.id as i32;
    let row = db::query!("SELECT coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .expect("authenticated user");
    let all = row.try_get::<i16>("all_units")? == 1;
    let own = user.unit_code.as_deref().unwrap_or("roxwood");
    let unit = if all {
        requested.filter(|u| matches!(*u, "roxwood" | "alta")).unwrap_or(own)
    } else {
        own
    };
    Ok((unit.to_owned(), all))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<GroupFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let batch = filters.batch;
    if let Some(batch) = batch {
        autofill(&unit, batch).await?;
    }
    let medics = db::query!(
        r#"SELECT u.id,u.full_name,u.position,
      EXISTS(SELECT 1 FROM training_user_availability a WHERE a.user_id=u.id AND a.status='online') AS online,
      (lower(trim(u.role)) <> 'staff') AS mentor
      FROM user_rh u WHERE u.is_active=1 AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
        AND {batch}::integer IS NOT NULL
        AND ((u.batch={batch} AND u.position IN ('trainee','paramedic','co_asst'))
          OR lower(trim(u.role)) <> 'staff')
      ORDER BY lower(u.full_name)"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Medic> {
        Ok(Medic {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            position: r.try_get("position")?,
            online: r.try_get("online")?,
            mentor: r.try_get("mentor")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let mut groups = db::query!(
        r#"SELECT id,group_code,group_name,group_philosophy,target_member_count FROM training_groups
      WHERE lower(unit_code)=lower({unit}) AND batch={batch} AND status='active' ORDER BY id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Group> {
        Ok(Group {
            id: r.try_get("id")?,
            code: r.try_get("group_code")?,
            name: r.try_get("group_name")?,
            philosophy: r.try_get("group_philosophy")?,
            target_member_count: r.try_get("target_member_count")?,
            members: Vec::new(),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    for group in &mut groups {
        let id = group.id;
        group.members = db::query!(
            r#"SELECT u.full_name,u.position,u.jenis_kelamin,m.member_role,m.assignment_source FROM training_group_members m
          JOIN user_rh u ON u.id=m.user_id WHERE m.group_id={id} AND m.is_active=1 ORDER BY m.member_role,u.full_name"#
        )
        .select()
        .await?
        .into_iter()
        .map(|r| -> laravel::Result<GroupMember> {
            Ok(GroupMember {
                name: r.try_get("full_name")?,
                role: r.try_get("member_role")?,
                position: r.try_get("position")?,
                gender: r.try_get("jenis_kelamin")?,
                assignment_source: r.try_get("assignment_source")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    }
    let user_id = user.id as i32;
    let presence = db::query!(
        "SELECT user_id FROM training_user_availability WHERE user_id={user_id} AND status='online' LIMIT 1"
    )
    .select_one()
    .await?
    .is_some();
    let source = db::query!(
        "SELECT data::text AS data, captured_at::text AS captured_at FROM training_group_source_snapshots
         WHERE lower(unit_code)=lower({unit}) AND batch={batch}::integer"
    )
    .select_one()
    .await?;
    let source = source
        .map(|row| -> laravel::Result<SourceBatch> {
            let data: String = row.try_get("data")?;
            Ok(SourceBatch {
                captured_at: row.try_get("captured_at")?,
                data: serde_json::from_str(&data)?,
            })
        })
        .transpose()?;
    Ok(inertia::render(
        "TrainingGroups",
        props! { batch, medics, groups, presence, source, unit, can_choose_unit, draft_scope => user.id, can_manage => can_manage(&user) },
    ))
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<GroupExportFilters>,
) -> laravel::Result<Download> {
    let Some(batch) = filters.batch else {
        invalid!(batch => "Pilih batch terlebih dahulu.");
    };
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let (unit, _) = selected_unit(&user, filters.unit.as_deref()).await?;
    let groups = db::query!(
        r#"SELECT id,group_code,group_name,group_philosophy FROM training_groups
        WHERE lower(unit_code)=lower({unit}) AND batch={batch} AND status='active' ORDER BY id"#
    )
    .select()
    .await?;
    let mut values = Vec::new();
    let mut lines = vec![format!("Kelompok Aktif Batch {batch}"), "=".repeat(28)];
    for group in groups {
        let id: i32 = group.try_get("id")?;
        let members = db::query!(
            r#"SELECT u.full_name,u.position,u.jenis_kelamin,m.member_role
            FROM training_group_members m JOIN user_rh u ON u.id=m.user_id
            WHERE m.group_id={id} AND m.is_active=1 ORDER BY u.full_name"#
        )
        .select()
        .await?;
        let mut mentors = Vec::new();
        let mut trainees = Vec::new();
        let mut text_members = Vec::new();
        for member in members {
            let name: String = member.try_get("full_name")?;
            let role: String = member.try_get("member_role")?;
            if role == "mentor" {
                mentors.push(name);
            } else {
                let position: Option<String> = member.try_get("position")?;
                let label = super::staff_search::position_label(position.as_deref());
                let gender: Option<String> = member.try_get("jenis_kelamin")?;
                text_members.push(format!("- {name} / {label} / {}", gender.as_deref().unwrap_or("-")));
                trainees.push(format!("{name} ({label})"));
            }
        }
        let code: String = group.try_get("group_code")?;
        let name: String = group.try_get("group_name")?;
        let philosophy: Option<String> = group.try_get("group_philosophy")?;
        lines.extend([
            String::new(),
            format!("{}. {name}", values.len() + 1),
            format!("Kode: {code}"),
            format!("Filosofi: {}", philosophy.as_deref().unwrap_or("-")),
            format!("Mentor: {}", mentors.join(", ")),
            "Anggota:".into(),
        ]);
        lines.extend(text_members);
        values.push((
            code,
            name,
            philosophy,
            mentors.join(", "),
            trainees.len(),
            trainees.join(", "),
        ));
    }
    if filters.format.as_deref() == Some("text") {
        return Ok(Download::new(
            format!("kelompok-batch-{batch}.txt"),
            lines.join("\r\n").into_bytes(),
        ));
    }
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Kelompok")?;
        for (col, title) in [
            "Batch",
            "Kode",
            "Nama Kelompok",
            "Filosofi",
            "Mentor",
            "Jumlah Anggota",
            "Anggota",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(0, col as u16, *title)?;
        }
        for (i, (code, name, philosophy, mentors, count, members)) in values.iter().enumerate() {
            let row = (i + 1) as u32;
            sheet.write_number(row, 0, batch as f64)?;
            sheet.write_number(row, 5, *count as f64)?;
            for (col, value) in [
                (1, code.as_str()),
                (2, name.as_str()),
                (3, philosophy.as_deref().unwrap_or("")),
                (4, mentors.as_str()),
                (6, members.as_str()),
            ] {
                sheet.write_string(row, col, value)?;
            }
        }
        sheet.set_freeze_panes(1, 0)?;
        sheet.autofit();
        workbook.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    Ok(Download::new(format!("kelompok-batch-{batch}.xlsx"), bytes))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<GenerateGroups>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let (unit, _) = selected_unit(&user, form.unit.as_deref()).await?;
    let request_id = enqueue_generation(user.id as i32, &unit, form.batch, form.group_size, &form.mentor_ids).await?;
    Ok(Redirect::to(&format!(
        "/dashboard/ai_queue_wait.php?job_id={request_id}"
    )))
}

pub(crate) async fn generate_groups(
    actor: i32,
    unit: &str,
    batch: i32,
    size: i32,
    mentor_ids: &[i32],
) -> laravel::Result<(i32, Vec<i32>, usize, usize)> {
    let outcome = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({unit}), 0)").select_one().await?;
        let rows = db::query!(tx, r#"SELECT u.id,u.role,u.jenis_kelamin,
          (lower(trim(u.role)) <> 'staff') AS mentor
          FROM user_rh u JOIN training_user_availability a ON a.user_id=u.id AND a.status='online'
          WHERE u.is_active=1 AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
          AND (lower(trim(u.role)) <> 'staff' OR
            (u.role='Staff' AND u.batch={batch} AND u.position IN ('trainee','paramedic','co_asst')))
          ORDER BY random()"#).select().await?;
        let mut trainees = Vec::new();
        let mut available = Vec::new();
        for row in rows {
            let id: i32 = row.try_get("id")?;
            if row.try_get::<bool>("mentor")? { available.push(id); }
            else {
                let gender: Option<String> = row.try_get("jenis_kelamin")?;
                trainees.push((id, gender.as_deref().is_some_and(|g| g.trim()=="Perempuan")));
            }
        }
        if trainees.is_empty() { return Ok((2, Vec::new(), 0, 0)); }
        let mut preferred = Vec::new();
        for id in mentor_ids {
            if !available.contains(id) || preferred.contains(id) { continue; }
            preferred.push(*id);
        }
        let trainee_count = trainees.len();
        let manager_count = available.len();
        preferred.extend(available.into_iter().filter(|id| !mentor_ids.contains(id)));
        let count = trainees.len().div_ceil(size as usize);
        let mut pools: Vec<Vec<(i32,bool)>> = vec![Vec::new(); count];
        for (id, female) in trainees.iter().filter(|(_,female)| *female).chain(trainees.iter().filter(|(_,female)| !*female)) {
            let index = (0..count).min_by_key(|i| {
                let females = pools[*i].iter().filter(|(_,f)| *f).count();
                let total = pools[*i].len();
                if *female { (females,total,*i) } else { (total,females,*i) }
            }).unwrap_or(0);
            pools[index].push((*id,*female));
        }
        db::query!(tx, r#"UPDATE training_group_members SET is_active=0,unassigned_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          WHERE is_active=1 AND group_id IN (SELECT id FROM training_groups WHERE unit_code={unit} AND batch={batch} AND status='active')"#)
          .statement().await?;
        db::query!(tx, r#"UPDATE training_groups SET status='closed',updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          WHERE unit_code={unit} AND batch={batch} AND status='active'"#).statement().await?;
        let mut created = Vec::new();
        for (i,pool) in pools.into_iter().enumerate() {
            let (device, philosophy) = DEVICE_CATALOG[i % DEVICE_CATALOG.len()];
            let code = format!("B{batch:02}-G{:02}",i+1);
            let name = format!("Kelompok {device}");
            let row = db::query!(tx, r#"INSERT INTO training_groups
              (unit_code,batch,group_code,group_name,group_philosophy,mentor_summary,target_member_count,generated_by,status)
              VALUES ({unit},{batch},{code},{name},{philosophy},NULL,{size},{actor},'active') RETURNING id"#)
              .select_one().await?.expect("group inserted");
            let group: i32 = row.try_get("id")?;
            created.push(group);
            for (member, _) in pool {
                db::query!(tx, "INSERT INTO training_group_members (group_id,user_id,member_role,assignment_source,is_active) VALUES ({group},{member},'trainee','generated',1)").statement().await?;
            }
            let group_mentors: Vec<i32> = preferred.iter().enumerate().filter(|(index,_)| index % count == i).map(|(_,id)| *id).collect();
            for mentor in group_mentors {
                let source = if mentor_ids.contains(&mentor) { "manual_manager" } else { "generated" };
                db::query!(tx, "INSERT INTO training_group_members (group_id,user_id,member_role,assignment_source,is_active) VALUES ({group},{mentor},'mentor',{source},1)").statement().await?;
            }
            db::query!(tx, r#"UPDATE training_groups SET mentor_summary=coalesce(
              (SELECT 'Mentor: ' || string_agg(u.full_name, ', ' ORDER BY u.full_name)
               FROM training_group_members m JOIN user_rh u ON u.id=m.user_id
               WHERE m.group_id={group} AND m.member_role='mentor' AND m.is_active=1),
              'Mentor akan mengikuti pembagian online yang tersedia.') WHERE id={group}"#)
              .statement().await?;
        }
        Ok((0, created, trainee_count, manager_count))
    }).await?;
    Ok(outcome)
}

async fn enqueue_generation(actor: i32, unit: &str, batch: i32, size: i32, mentors: &[i32]) -> laravel::Result<i64> {
    use crate::jobs::training_groups::GenerateTrainingGroups;
    use sha2::{Digest, Sha256};
    let key = format!("training-group-generate:{unit}:{batch}");
    let hash = Sha256::digest(key.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let refs = serde_json::json!({"unit":unit,"batch":batch,"group_size":size,"mentor_ids":mentors}).to_string();
    let id = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(875321905)").statement().await?;
        let existing = db::query!(tx, "SELECT id,requester_id FROM system_ai_request_queue WHERE active_dedupe_key={hash}").select_one().await?;
        if let Some(row) = existing { return Ok(Some((row.try_get::<i64>("id")?, false, row.try_get::<i32>("requester_id")?))); }
        let capacity: i32 = db::query!(tx, "SELECT coalesce((SELECT ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1),100) AS capacity")
            .select_one().await?.unwrap().try_get("capacity")?;
        let queued: i64 = db::query!(tx, "SELECT count(*) AS n FROM system_ai_request_queue WHERE status='queued'")
            .select_one().await?.unwrap().try_get("n")?;
        if queued >= i64::from(capacity.max(1)) { return Ok(None); }
        let row = db::query!(tx, "INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ('training_group_generate',{actor},'Pembuatan kelompok training',jsonb_set({refs}::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text,{hash},{hash}) RETURNING id").select_one().await?.unwrap();
        Ok(Some((row.try_get::<i64>("id")?, true, actor)))
    }).await?;
    let Some(id) = id else {
        invalid!(mentor_ids => "Antrean pembuatan kelompok penuh.");
    };
    if id.2 != actor {
        invalid!(mentor_ids => "Pembuatan kelompok batch ini sedang diproses.");
    }
    if id.1
        && (GenerateTrainingGroups { request_id: id.0 })
            .dispatch()
            .on_queue("interviews")
            .await
            .is_err()
    {
        db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={id.0}").statement().await?;
    }
    Ok(id.0)
}

pub async fn close(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<CloseGroups>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let (unit, _) = selected_unit(&user, form.unit.as_deref()).await?;
    let batch = form.batch;
    close_groups(&unit, batch).await?;
    Ok(
        Redirect::to(&format!("/dashboard/training-groups?batch={batch}&unit={unit}"))
            .with("status", "Kelompok batch ditutup."),
    )
}

async fn close_groups(unit: &str, batch: i32) -> laravel::Result<()> {
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({unit}), 0)").select_one().await?;
        db::query!(tx, r#"UPDATE training_group_members SET is_active=0,unassigned_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          WHERE is_active=1 AND group_id IN (SELECT id FROM training_groups WHERE unit_code={unit} AND batch={batch} AND status='active')"#).statement().await?;
        db::query!(tx, r#"UPDATE training_groups SET status='closed',updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          WHERE unit_code={unit} AND batch={batch} AND status='active'"#).statement().await?;
        Ok(())
    }).await?;
    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyGroups {
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    #[validate(min_value(1), max_value(20))]
    group_size: Option<i32>,
    #[validate(max_length(2000))]
    preferred_manager_ids: Option<String>,
    open_batch: Option<String>,
    generate_training_groups: Option<String>,
    close_training_groups: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(form): Valid<LegacyGroups>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let Some(batch) = form.batch else {
        invalid!(batch => "Batch wajib diisi angka 1 sampai 26.");
    };
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    let redirect = format!("/dashboard/training-groups?batch={batch}&unit={unit}");
    match (
        form.open_batch.is_some(),
        form.generate_training_groups.is_some(),
        form.close_training_groups.is_some(),
    ) {
        (true, false, false) => Ok(Redirect::to(&redirect)),
        (false, true, false) => {
            let Some(size) = form.group_size else {
                invalid!(group_size => "Jumlah trainee per kelompok wajib diisi.");
            };
            let mut mentors = Vec::new();
            for value in form
                .preferred_manager_ids
                .as_deref()
                .unwrap_or_default()
                .split(',')
                .filter(|v| !v.trim().is_empty())
            {
                let Ok(id) = value.trim().parse::<i32>() else {
                    invalid!(preferred_manager_ids => "ID mentor tidak valid.");
                };
                if id > 0 && !mentors.contains(&id) {
                    mentors.push(id);
                }
            }
            if mentors.len() > 100 {
                invalid!(preferred_manager_ids => "Maksimal 100 mentor.");
            }
            let request_id = enqueue_generation(user.id as i32, &unit, batch, size, &mentors).await?;
            Ok(Redirect::to(&format!(
                "/dashboard/ai_queue_wait.php?job_id={request_id}"
            )))
        }
        (false, false, true) => {
            close_groups(&unit, batch).await?;
            Ok(Redirect::to(&redirect).with("status", "Kelompok batch ditutup."))
        }
        _ => {
            invalid!(batch => "Aksi kelompok tidak valid.");
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct TrainingPresence {
    #[validate(required, one_of("online", "offline"))]
    status: String,
    #[validate(one_of("availability", "groups"))]
    return_to: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

pub async fn presence(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<TrainingPresence>,
) -> laravel::Result<Redirect> {
    let id = user.id as i32;
    let (unit, _) = selected_unit(&user, form.unit.as_deref()).await?;
    set_presence(id, &form.status, &unit).await?;
    let destination = if form.return_to.as_deref() == Some("availability") || !can_manage(&user) {
        format!("/dashboard/user-availability?unit={unit}")
    } else {
        format!("/dashboard/training-groups?unit={unit}")
    };
    Ok(Redirect::to(destination).with("status", "Status ketersediaan diperbarui."))
}

pub(crate) async fn set_presence(id: i32, status: &str, unit: &str) -> laravel::Result<()> {
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(71829, {id})").select_one().await?;
        if status == "online" {
            db::query!(tx, r#"INSERT INTO training_user_availability_sessions (user_id,session_number,session_start)
              SELECT {id},coalesce(max(session_number),0)+1,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
              FROM training_user_availability_sessions WHERE user_id={id}
              HAVING NOT EXISTS(SELECT 1 FROM training_user_availability_sessions WHERE user_id={id} AND session_end IS NULL)"#)
              .statement().await?;
        } else {
            db::query!(tx, r#"UPDATE training_user_availability_sessions SET session_end=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
              duration_seconds=greatest(extract(epoch FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-session_start))::integer,0),
              end_reason='manual_offline' WHERE user_id={id} AND session_end IS NULL"#).statement().await?;
        }
        db::query!(tx, r#"INSERT INTO training_user_availability
          (user_id,status,last_activity_at,last_confirm_at,current_session_number,created_at,updated_at)
          SELECT {id},{status},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            CASE WHEN {status}='offline' THEN 0 ELSE
              coalesce((SELECT max(session_number) FROM training_user_availability_sessions WHERE user_id={id}),0) END,
            CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          ON CONFLICT (user_id) DO UPDATE SET status=EXCLUDED.status,
            last_activity_at=EXCLUDED.last_activity_at,last_confirm_at=EXCLUDED.last_confirm_at,
            current_session_number=EXCLUDED.current_session_number"#).statement().await?;
        if status == "online" {
            autofill_in(tx, unit, None).await?;
        }
        Ok(())
    }).await?;
    Ok(())
}

fn can_manage(user: &UserRh) -> bool {
    !user.role.trim().eq_ignore_ascii_case("staff")
}

pub(crate) const DEVICE_CATALOG: &[(&str, &str)] = &[
    (
        "Stetoskop",
        "Melambangkan ketelitian dalam mendengar, memahami, dan merespons kebutuhan tim dengan presisi.",
    ),
    (
        "Defibrilator",
        "Melambangkan keberanian mengambil tindakan cepat saat tim menghadapi tekanan tinggi.",
    ),
    (
        "Laringoskop",
        "Melambangkan kemampuan membuka jalan saat situasi rumit dan keputusan harus jelas.",
    ),
    (
        "Ventilator",
        "Melambangkan dukungan berkelanjutan agar anggota tim tetap stabil dan produktif.",
    ),
    (
        "Infus",
        "Melambangkan konsistensi suplai energi, disiplin, dan ritme kerja yang terjaga.",
    ),
    (
        "USG",
        "Melambangkan ketajaman membaca situasi sebelum menentukan langkah bersama.",
    ),
    (
        "Otoskop",
        "Melambangkan perhatian pada detail kecil yang sering menentukan kualitas hasil besar.",
    ),
    (
        "Nebulizer",
        "Melambangkan kemampuan menenangkan keadaan dan memulihkan fokus tim.",
    ),
    (
        "Forceps",
        "Melambangkan ketepatan tangan dan koordinasi saat menangani pekerjaan sensitif.",
    ),
    (
        "Syringe Pump",
        "Melambangkan kontrol yang presisi, stabil, dan tidak tergesa-gesa dalam eksekusi.",
    ),
    (
        "Pulse Oximeter",
        "Melambangkan kebiasaan memantau kondisi tim secara real-time dan objektif.",
    ),
    (
        "Ambu Bag",
        "Melambangkan kesiapan menjadi penopang utama ketika tim butuh dorongan cepat.",
    ),
];

struct GroupCapacity {
    id: i32,
    batch: i32,
    capacity: i32,
    trainees: usize,
    women: usize,
    mentors: usize,
}

async fn autofill(unit: &str, batch: i32) -> laravel::Result<()> {
    db::transaction(async |tx| autofill_in(tx, unit, Some(batch)).await).await
}

pub(crate) async fn autofill_all(unit: &str) -> laravel::Result<()> {
    db::transaction(async |tx| autofill_in(tx, unit, None).await).await
}

async fn autofill_in(tx: &mut laravel::db::AnyTransaction<'_>, unit: &str, batch: Option<i32>) -> laravel::Result<()> {
    use std::collections::HashSet;
    db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({unit}), 0)")
        .select_one()
        .await?;
    let groups = db::query!(
        tx,
        r#"SELECT g.id,g.batch,g.target_member_count,
          count(m.id) FILTER (WHERE m.member_role='trainee') AS trainees,
          count(m.id) FILTER (WHERE m.member_role='trainee' AND u.jenis_kelamin='Perempuan') AS women,
          count(m.id) FILTER (WHERE m.member_role='mentor') AS mentors
          FROM training_groups g LEFT JOIN training_group_members m ON m.group_id=g.id AND m.is_active=1
          LEFT JOIN user_rh u ON u.id=m.user_id
          WHERE g.unit_code={unit} AND ({batch}::integer IS NULL OR g.batch={batch}) AND g.status='active'
          GROUP BY g.id ORDER BY g.batch,g.id"#
    )
    .select()
    .await?;
    let mut capacities = Vec::new();
    for group in groups {
        capacities.push(GroupCapacity {
            id: group.try_get("id")?,
            batch: group.try_get("batch")?,
            capacity: group.try_get("target_member_count")?,
            trainees: group.try_get::<i64>("trainees")? as usize,
            women: group.try_get::<i64>("women")? as usize,
            mentors: group.try_get::<i64>("mentors")? as usize,
        });
    }
    if capacities.is_empty() {
        return Ok(());
    }
    let assigned = db::query!(
        tx,
        r#"SELECT DISTINCT m.user_id,m.member_role FROM training_group_members m
          JOIN training_groups g ON g.id=m.group_id WHERE g.unit_code={unit} AND g.status='active' AND m.is_active=1"#
    )
    .select()
    .await?;
    let mut assigned_trainees = HashSet::new();
    let mut assigned_mentors = HashSet::new();
    for row in assigned {
        let id = row.try_get::<i32>("user_id")?;
        if row.try_get::<String>("member_role")? == "mentor" {
            assigned_mentors.insert(id);
        } else {
            assigned_trainees.insert(id);
        }
    }
    let online = db::query!(
        tx,
        r#"SELECT u.id,u.role,u.jenis_kelamin,u.batch,u.position
          FROM user_rh u JOIN training_user_availability a ON a.user_id=u.id AND a.status='online'
          WHERE u.is_active=1 AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
          ORDER BY u.full_name,u.id"#
    )
    .select()
    .await?;
    let mut mentors = Vec::new();
    for row in online {
        let id: i32 = row.try_get("id")?;
        let role: String = row.try_get("role")?;
        if !role.trim().eq_ignore_ascii_case("staff") {
            if !assigned_mentors.contains(&id) {
                mentors.push(id);
            }
            continue;
        }
        if assigned_trainees.contains(&id) {
            continue;
        }
        let member_batch: Option<i32> = row.try_get("batch")?;
        let position: Option<String> = row.try_get("position")?;
        if !matches!(position.as_deref(), Some("trainee" | "paramedic" | "co_asst")) {
            continue;
        }
        let gender: Option<String> = row.try_get("jenis_kelamin")?;
        let female = gender.as_deref().is_some_and(|g| g.trim() == "Perempuan");
        let index = (0..capacities.len())
            .filter(|i| {
                Some(capacities[*i].batch) == member_batch
                    && capacities[*i].trainees < capacities[*i].capacity.max(0) as usize
            })
            .min_by_key(|i| {
                let g = &capacities[*i];
                if female {
                    (g.women, g.trainees, *i)
                } else {
                    (g.trainees, g.women, *i)
                }
            });
        if let Some(index) = index {
            let group = &mut capacities[index];
            let group_id = group.id;
            db::query!(
                tx,
                "INSERT INTO training_group_members (group_id,user_id,member_role,assignment_source,is_active)
                  VALUES ({group_id},{id},'trainee','auto_online_fill',1)"
            )
            .statement()
            .await?;
            group.trainees += 1;
            if female {
                group.women += 1;
            }
            assigned_trainees.insert(id);
        }
    }
    for id in mentors {
        let index = (0..capacities.len())
            .filter(|i| capacities[*i].mentors < 2)
            .min_by_key(|i| (capacities[*i].mentors, *i));
        if let Some(index) = index {
            let group_id = capacities[index].id;
            db::query!(
                tx,
                "INSERT INTO training_group_members (group_id,user_id,member_role,assignment_source,is_active)
                  VALUES ({group_id},{id},'mentor','auto_online_fill',1)"
            )
            .statement()
            .await?;
            capacities[index].mentors += 1;
        }
    }
    Ok(())
}

pub(crate) async fn queue_identities(actor: i32, unit: &str, batch: i32, groups: Vec<i32>) -> laravel::Result<()> {
    use crate::jobs::training_groups::GenerateGroupIdentities;
    use sha2::{Digest, Sha256};

    let ready = db::query!(
        r#"SELECT
        coalesce((SELECT is_enabled FROM system_ai_settings ORDER BY id LIMIT 1),0)=1
        AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1
        AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS ready"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<bool>("ready")?;
    if !ready {
        return Ok(());
    }
    let counts = db::query!(r#"SELECT count(*) FILTER (WHERE status IN ('queued','running')) AS active,
        count(*) FILTER (WHERE requester_id={actor} AND queued_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)::timestamp) AS today,
        coalesce((SELECT ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1),0) AS capacity,
        coalesce((SELECT daily_request_limit FROM system_ai_settings ORDER BY id LIMIT 1),0) AS daily
        FROM system_ai_request_queue"#).select_one().await?.unwrap();
    let capacity: i32 = counts.try_get("capacity")?;
    let daily: i32 = counts.try_get("daily")?;
    if (capacity > 0 && counts.try_get::<i64>("active")? >= i64::from(capacity))
        || (daily > 0 && counts.try_get::<i64>("today")? >= i64::from(daily))
    {
        return Ok(());
    }
    let refs = serde_json::json!({"unit":unit,"batch":batch,"groups":groups}).to_string();
    let hash = Sha256::digest(format!("training-groups:{:?}", groups).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let row = db::query!(
        r#"INSERT INTO system_ai_request_queue
        (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key)
        VALUES ('training_group_identity',{actor},'Identitas kelompok training',{refs},{hash},{hash})
        ON CONFLICT (active_dedupe_key) DO NOTHING RETURNING id"#
    )
    .select_one()
    .await?;
    if let Some(row) = row {
        let request_id: i64 = row.try_get("id")?;
        if (GenerateGroupIdentities {
            request_id,
            actor,
            unit: unit.to_owned(),
            batch,
            groups,
        })
        .dispatch()
        .on_queue("interviews")
        .await
        .is_err()
        {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={request_id}").statement().await?;
        }
    }
    Ok(())
}
