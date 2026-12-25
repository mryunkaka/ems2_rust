use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

#[derive(Serialize)]
struct Emt {
    id: i64,
    name: String,
    cid: String,
    target: i64,
    active: bool,
    delivered: i64,
    created: String,
    creator: Option<String>,
}
#[derive(Serialize)]
struct Delivery {
    id: i64,
    name: String,
    cid: String,
    unit: String,
    actor: String,
    date: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EmtInput {
    #[validate(required, max_length(150))]
    name: String,
    #[validate(required, max_length(100))]
    cid: String,
    #[validate(min_value(1), max_value(1000000))]
    target: i64,
    active: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeliveryInput {
    #[validate(min_value(1))]
    emt_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: String,
    emt_id: Option<i64>,
    delivery_id: Option<i64>,
    full_name: Option<String>,
    cid: Option<String>,
    target_patients: Option<i64>,
    is_active: Option<i32>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<Redirect> {
    match form.action.as_str() {
        "create_emt" | "update_emt" => {
            let id = if form.action == "update_emt" {
                Some(form.emt_id.filter(|id| *id > 0).or_abort(400)?)
            } else {
                None
            };
            save(
                &user,
                id,
                EmtInput {
                    name: form.full_name.unwrap_or_default(),
                    cid: form.cid.unwrap_or_default(),
                    target: form.target_patients.unwrap_or_default(),
                    active: form.is_active.unwrap_or(1) == 1,
                },
            )
            .await
        }
        "create_delivery" => {
            deliver(
                Authenticated(user),
                Valid(DeliveryInput {
                    emt_id: form.emt_id.filter(|id| *id > 0).or_abort(400)?,
                }),
            )
            .await
        }
        "delete_delivery" => {
            destroy_delivery(
                Authenticated(user),
                Params(form.delivery_id.filter(|id| *id > 0).or_abort(400)?),
            )
            .await
        }
        "delete_emt" => {
            destroy(
                Authenticated(user),
                Params(form.emt_id.filter(|id| *id > 0).or_abort(400)?),
            )
            .await
        }
        _ => {
            invalid!(action => "Aksi EMT DOJ tidak dikenali.");
        }
    }
}

fn can_manage(user: &UserRh) -> bool {
    matches!(
        normalize_role(&user.role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

async fn can_deliver(user: &UserRh) -> laravel::Result<bool> {
    if can_manage(user) {
        return Ok(true);
    }
    let id = user.id as i32;
    let division = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get::<Option<String>>("division")?
        .unwrap_or_default();
    Ok(normalize_division(&division) == "medis")
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let manage = can_manage(&user);
    let input = can_deliver(&user).await?;
    let items = db::query!(
        r#"SELECT e.id,e.full_name,e.cid,e.target_patients,e.is_active,count(d.id)::bigint AS delivered,
      to_char(e.created_at,'YYYY-MM-DD HH24:MI') AS created,creator.full_name AS creator
      FROM emt_doj e LEFT JOIN user_rh creator ON creator.id=e.created_by
      LEFT JOIN emt_doj_deliveries d ON d.emt_id=e.id GROUP BY e.id,creator.full_name
      ORDER BY (count(d.id)>=e.target_patients) ASC,e.is_active DESC,e.created_at DESC,e.full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Emt> {
        Ok(Emt {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            cid: r.try_get("cid")?,
            target: r.try_get("target_patients")?,
            active: r.try_get::<i16>("is_active")? != 0,
            delivered: r.try_get("delivered")?,
            created: r.try_get("created")?,
            creator: r.try_get("creator")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let deliveries = db::query!(
        r#"SELECT d.id,e.full_name,e.cid,d.unit_code,d.input_by_name_snapshot,
      to_char(d.delivered_at,'YYYY-MM-DD HH24:MI') AS date FROM emt_doj_deliveries d JOIN emt_doj e ON e.id=d.emt_id
      ORDER BY d.delivered_at DESC,d.id DESC LIMIT 300"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Delivery> {
        Ok(Delivery {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            cid: r.try_get("cid")?,
            unit: r.try_get("unit_code")?,
            actor: r.try_get("input_by_name_snapshot")?,
            date: r.try_get("date")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("EmtDoj", props! { items,deliveries,manage,input }))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<EmtInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, form).await
}
pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<EmtInput>,
) -> laravel::Result<Redirect> {
    save(&user, Some(id), form).await
}
async fn save(user: &UserRh, id: Option<i64>, form: EmtInput) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let name = form.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let cid: String = form
        .cid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if name.is_empty()
        || name.chars().count() > 150
        || !(6..=20).contains(&cid.len())
        || cid.chars().all(|c| c.is_ascii_digit())
    {
        invalid!(cid => "Nama atau CID tidak valid.");
    }
    if !(1..=1000000).contains(&form.target) {
        invalid!(target => "Target pasien tidak valid.");
    }
    let actor = user.id as i32;
    db::transaction(async |tx| {
        let lock = format!("emt-cid:{cid}");
        db::query!(tx,"SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        let current = id.unwrap_or(0);
        let duplicate = db::query!(tx,"SELECT id FROM emt_doj WHERE cid={cid} AND id<>{current}").select_one().await?;
        if duplicate.is_some() { invalid!(cid => "CID sudah terdaftar."); }
        if let Some(id) = id {
            let row = db::query!(tx,"SELECT id FROM emt_doj WHERE id={id} FOR UPDATE").select_one().await?;
            if row.is_none() { laravel::abort!(404); }
            let count = db::query!(tx,"SELECT count(*)::bigint AS count FROM emt_doj_deliveries WHERE emt_id={id}").select_one().await?.or_abort(500)?.try_get::<i64>("count")?;
            if form.target < count { invalid!(target => "Target tidak boleh lebih kecil dari jumlah pengantaran."); }
            let active = i16::from(form.active);
            db::query!(tx,"UPDATE emt_doj SET full_name={name},cid={cid},target_patients={form.target},is_active={active} WHERE id={id}").statement().await?;
        } else {
            db::query!(tx,"INSERT INTO emt_doj (full_name,cid,target_patients,created_by) VALUES ({name},{cid},{form.target},{actor})").statement().await?;
        }
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/emt-doj").with("status", "Data EMT DOJ berhasil disimpan."))
}

pub async fn deliver(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<DeliveryInput>,
) -> laravel::Result<Redirect> {
    if !can_deliver(&user).await? {
        laravel::abort!(403);
    }
    let id = form.emt_id;
    let actor = user.id as i32;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let name = user.full_name.clone();
    db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT target_patients,is_active FROM emt_doj WHERE id={id} FOR UPDATE").select_one().await?.or_abort(404)?;
        if row.try_get::<i16>("is_active")? == 0 { invalid!(emt_id => "EMT tidak aktif."); }
        let target:i64 = row.try_get("target_patients")?;
        let count = db::query!(tx,"SELECT count(*)::bigint AS count FROM emt_doj_deliveries WHERE emt_id={id}").select_one().await?.or_abort(500)?.try_get::<i64>("count")?;
        if count >= target { invalid!(emt_id => "Target pengantaran sudah terpenuhi."); }
        db::query!(tx,"INSERT INTO emt_doj_deliveries (emt_id,unit_code,input_by_user_id,input_by_name_snapshot,delivered_at) VALUES ({id},{unit},{actor},{name},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')").statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/emt-doj").with("status", "Pengantaran pasien berhasil dicatat."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    if db::query!("DELETE FROM emt_doj WHERE id={id} RETURNING id")
        .select_one()
        .await?
        .is_none()
    {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/emt-doj").with("status", "Data EMT DOJ dihapus."))
}
pub async fn destroy_delivery(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    if db::query!("DELETE FROM emt_doj_deliveries WHERE id={id} RETURNING id")
        .select_one()
        .await?
        .is_none()
    {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/emt-doj").with("status", "Riwayat pengantaran dihapus."))
}
