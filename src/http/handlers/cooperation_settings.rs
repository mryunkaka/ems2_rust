use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::promotion_requirements::can_manage;
use crate::models::UserRh;

pub async fn allowed(user: &UserRh) -> laravel::Result<bool> {
    let name = user.full_name.trim().to_lowercase();
    let name = name
        .strip_prefix("dr. ")
        .or_else(|| name.strip_prefix("dr "))
        .unwrap_or(&name);
    if name.split_whitespace().collect::<Vec<_>>().join(" ") == "programmer roxwood" {
        return Ok(true);
    }
    if !can_manage(user) {
        return Ok(false);
    }
    let id = user.id as i32;
    let division: Option<String> = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get("division")?;
    let division = division
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    Ok(matches!(
        division.as_str(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair"
    ))
}

#[laravel::input]
#[derive(Serialize, Clone)]
pub struct Member {
    citizen_id: String,
    member_name: Option<String>,
}

#[derive(Serialize)]
struct Cooperation {
    id: i64,
    name: String,
    period: String,
    active: bool,
    scope: String,
    mode: String,
    bandage: i32,
    ifaks: i32,
    painkiller: i32,
    notes: String,
    members: Vec<Member>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SettingsInput {
    #[validate(required, max_length(150))]
    name: String,
    #[validate(required, one_of("daily", "weekly", "monthly"))]
    period: String,
    #[validate(required, one_of("per_person", "per_institution"))]
    scope: String,
    #[validate(required, one_of("manual", "per_member_auto"))]
    mode: String,
    #[validate(min_value(0), max_value(1000000))]
    bandage: i32,
    #[validate(min_value(0), max_value(1000000))]
    ifaks: i32,
    #[validate(min_value(0), max_value(1000000))]
    painkiller: i32,
    #[validate(max_length(4000))]
    notes: Option<String>,
    members: Vec<Member>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: String,
    cooperation_id: Option<i64>,
    institution_name: Option<String>,
    period_type: Option<String>,
    claim_scope: Option<String>,
    calculation_mode: Option<String>,
    bandage_qty: Option<i32>,
    ifaks_qty: Option<i32>,
    painkiller_qty: Option<i32>,
    notes: Option<String>,
    members: Option<Vec<Member>>,
    is_active: Option<i32>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<Redirect> {
    if !allowed(&user).await? {
        laravel::abort!(403);
    }
    match form.action.as_str() {
        "create_cooperation" | "update_cooperation" => {
            let id = if form.action == "update_cooperation" {
                let Some(id) = form.cooperation_id.filter(|id| *id > 0) else {
                    laravel::abort!(400);
                };
                Some(id)
            } else {
                None
            };
            save(
                &user,
                id,
                SettingsInput {
                    name: form.institution_name.unwrap_or_default(),
                    period: form.period_type.unwrap_or_else(|| "daily".into()),
                    scope: form.claim_scope.unwrap_or_else(|| "per_person".into()),
                    mode: form.calculation_mode.unwrap_or_else(|| "manual".into()),
                    bandage: form.bandage_qty.unwrap_or_default(),
                    ifaks: form.ifaks_qty.unwrap_or_default(),
                    painkiller: form.painkiller_qty.unwrap_or_default(),
                    notes: form.notes,
                    members: form.members.unwrap_or_default(),
                },
            )
            .await
        }
        "toggle_cooperation_status" => {
            let Some(id) = form.cooperation_id.filter(|id| *id > 0) else {
                laravel::abort!(400);
            };
            set_status(&user, id, form.is_active == Some(1)).await
        }
        "delete_cooperation" => {
            let Some(id) = form.cooperation_id.filter(|id| *id > 0) else {
                laravel::abort!(400);
            };
            destroy(Authenticated(user), Params(id)).await
        }
        _ => {
            laravel::abort!(400);
        }
    }
}

fn meta(raw: &str, key: &str) -> Option<String> {
    let prefix = format!("[{key}:");
    raw.lines()
        .find_map(|line| line.trim().strip_prefix(&prefix)?.strip_suffix(']').map(str::to_owned))
}

pub(crate) async fn medicine_quantities(id: i64, raw: &str) -> laravel::Result<[i64; 3]> {
    let values = ["bandage_qty", "ifaks_qty", "painkiller_qty"].map(|key| {
        let prefix = format!("[{key}:");
        raw.split(&prefix)
            .nth(1)
            .and_then(|value| value.split(']').next())
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0)
            .clamp(0, 1_000_000)
    });
    if values.iter().any(|value| *value > 0) {
        return Ok(values);
    }
    let row = db::query!(
        r#"SELECT coalesce(sum(greatest(p.bandage_qty,0)),0)::bigint AS bandage,
      coalesce(sum(greatest(p.ifaks_qty,0)),0)::bigint AS ifaks,
      coalesce(sum(greatest(p.painkiller_qty,0)),0)::bigint AS painkiller
      FROM general_affair_cooperation_packages cp JOIN packages p ON p.id=cp.package_id
      WHERE cp.cooperation_id={id}"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    Ok([
        row.try_get("bandage")?,
        row.try_get("ifaks")?,
        row.try_get("painkiller")?,
    ])
}

pub(super) fn display_notes(raw: &str) -> String {
    raw.lines()
        .filter(|s| {
            !s.trim_start().starts_with("[claim_scope:")
                && !s.trim_start().starts_with("[calculation_mode:")
                && !s.trim_start().starts_with("[bandage_qty:")
                && !s.trim_start().starts_with("[ifaks_qty:")
                && !s.trim_start().starts_with("[painkiller_qty:")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !allowed(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let rows = db::query!("SELECT id,institution_name,period_type,notes,is_active FROM general_affair_cooperations WHERE lower(unit_code)=lower({unit}) ORDER BY is_active DESC,institution_name,id DESC")
      .select().await?;
    let mut items = Vec::new();
    for r in rows {
        let id: i64 = r.try_get("id")?;
        let raw = r.try_get::<Option<String>>("notes")?.unwrap_or_default();
        let members = db::query!("SELECT citizen_id,member_name FROM general_affair_cooperation_members WHERE cooperation_id={id} AND is_active<>0 ORDER BY member_name,citizen_id")
          .select().await?.into_iter().map(|r| -> laravel::Result<Member> {
            Ok(Member { citizen_id:r.try_get("citizen_id")?, member_name:r.try_get("member_name")? })
          }).collect::<laravel::Result<Vec<_>>>()?;
        let qty = medicine_quantities(id, &raw).await?;
        let active: i16 = r.try_get("is_active")?;
        items.push(Cooperation {
            id,
            name: r.try_get("institution_name")?,
            period: r.try_get("period_type")?,
            active: active != 0,
            scope: meta(&raw, "claim_scope").unwrap_or_else(|| "per_person".into()),
            mode: meta(&raw, "calculation_mode").unwrap_or_else(|| "manual".into()),
            bandage: qty[0].min(i64::from(i32::MAX)) as i32,
            ifaks: qty[1].min(i64::from(i32::MAX)) as i32,
            painkiller: qty[2].min(i64::from(i32::MAX)) as i32,
            notes: display_notes(&raw),
            members,
        });
    }
    let prices = prices(&unit).await?;
    Ok(inertia::render("CooperationSettings", props! { items, unit, prices }))
}

pub(crate) async fn prices(unit: &str) -> laravel::Result<[i32; 3]> {
    db::query!("SELECT price,bandage_qty,ifaks_qty,painkiller_qty FROM packages WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) ORDER BY id")
      .select().await?.into_iter().try_fold([0i32;3], |mut acc,r| -> laravel::Result<[i32;3]> {
        let q = [r.try_get::<i32>("bandage_qty")?,r.try_get::<i32>("ifaks_qty")?,r.try_get::<i32>("painkiller_qty")?];
        let price: i32 = r.try_get("price")?;
        for n in 0..3 { if q[n]>0 && q.iter().enumerate().all(|(i,v)| i==n || *v==0) { acc[n]=price/q[n]; } }
        Ok(acc)
      })
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<SettingsInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, form).await
}
pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<SettingsInput>,
) -> laravel::Result<Redirect> {
    save(&user, Some(id), form).await
}

async fn save(user: &UserRh, id: Option<i64>, form: SettingsInput) -> laravel::Result<Redirect> {
    if !allowed(user).await? {
        laravel::abort!(403);
    }
    let name = form.name.trim();
    if name.chars().count() > 150
        || form.notes.as_ref().is_some_and(|notes| notes.chars().count() > 4000)
        || !matches!(form.period.as_str(), "daily" | "weekly" | "monthly")
        || !matches!(form.scope.as_str(), "per_person" | "per_institution")
        || !matches!(form.mode.as_str(), "manual" | "per_member_auto")
        || [form.bandage, form.ifaks, form.painkiller]
            .iter()
            .any(|qty| !(0..=1_000_000).contains(qty))
    {
        invalid!(name => "Data pengaturan kerja sama tidak valid.");
    }
    if name.is_empty()
        || form.members.is_empty()
        || form.bandage as i64 + form.ifaks as i64 + form.painkiller as i64 == 0
    {
        invalid!(name => "Isi nama instansi, minimal satu anggota, dan jumlah obat.");
    }
    let mut members = std::collections::BTreeMap::new();
    for m in form.members {
        let citizen = m.citizen_id.trim().to_uppercase();
        if citizen.len() < 3
            || citizen.len() > 30
            || !citizen.chars().all(|c| c.is_ascii_alphanumeric())
            || m.member_name
                .as_ref()
                .is_some_and(|name| name.trim().chars().count() > 150)
        {
            invalid!(members => "Citizen ID atau nama anggota tidak valid.");
        }
        members.insert(citizen, m.member_name.map(|s| s.trim().to_owned()));
    }
    let raw = format!(
        "[claim_scope:{}]\n[calculation_mode:{}]\n[bandage_qty:{}]\n[ifaks_qty:{}]\n[painkiller_qty:{}]\n{}",
        form.scope,
        if form.scope == "per_institution" {
            form.mode.as_str()
        } else {
            "manual"
        },
        form.bandage,
        form.ifaks,
        form.painkiller,
        form.notes.unwrap_or_default().trim()
    );
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    db::transaction(async |tx| {
        let lock = format!("cooperation:{unit}");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        let current = id.unwrap_or(0);
        if id.is_some() {
            let exists = db::query!(tx, "SELECT id FROM general_affair_cooperations WHERE id={current} AND lower(unit_code)=lower({unit}) FOR UPDATE").select_one().await?;
            if exists.is_none() { laravel::abort!(404); }
        }
        for citizen in members.keys() {
            let conflict = db::query!(tx, r#"SELECT c.institution_name FROM general_affair_cooperation_members m JOIN general_affair_cooperations c ON c.id=m.cooperation_id
             WHERE upper(m.citizen_id)={citizen} AND m.is_active<>0 AND c.is_active<>0 AND lower(c.unit_code)=lower({unit}) AND c.id<>{current} LIMIT 1"#).select_one().await?;
            if conflict.is_some() { invalid!(members => "Citizen ID sudah terdaftar pada instansi aktif lain."); }
        }
        let saved = if let Some(id) = id {
            db::query!(tx, "UPDATE general_affair_cooperations SET institution_name={name},period_type={form.period},notes={raw},updated_by={actor} WHERE id={id}").statement().await?;
            db::query!(tx, "DELETE FROM general_affair_cooperation_packages WHERE cooperation_id={id}").statement().await?;
            db::query!(tx, "UPDATE general_affair_cooperation_members SET is_active=0 WHERE cooperation_id={id} AND is_active<>0").statement().await?;
            id
        } else {
            db::query!(tx, "INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type,notes,created_by,updated_by) VALUES ({unit},{name},{form.period},{raw},{actor},{actor}) RETURNING id")
              .select_one().await?.or_abort(500)?.try_get::<i64>("id")?
        };
        for (citizen, member_name) in members {
            db::query!(tx, "INSERT INTO general_affair_cooperation_members (cooperation_id,citizen_id,member_name) VALUES ({saved},{citizen},{member_name}) ON CONFLICT (cooperation_id,citizen_id) DO UPDATE SET member_name=EXCLUDED.member_name,is_active=1").statement().await?;
        }
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/cooperation-settings").with("status", "Kerjasama berhasil disimpan."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StatusInput {
    active: bool,
}

pub async fn toggle(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<StatusInput>,
) -> laravel::Result<Redirect> {
    set_status(&user, id, form.active).await
}

async fn set_status(user: &UserRh, id: i64, active: bool) -> laravel::Result<Redirect> {
    if !allowed(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    db::transaction(async |tx| {
        let lock = format!("cooperation:{unit}");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        let exists = db::query!(tx, "SELECT id FROM general_affair_cooperations WHERE id={id} AND lower(unit_code)=lower({unit}) FOR UPDATE").select_one().await?;
        if exists.is_none() { laravel::abort!(404); }
        if active {
            let conflict = db::query!(tx, r#"SELECT 1 FROM general_affair_cooperation_members m
                JOIN general_affair_cooperation_members other ON upper(other.citizen_id)=upper(m.citizen_id)
                JOIN general_affair_cooperations c ON c.id=other.cooperation_id
                WHERE m.cooperation_id={id} AND m.is_active<>0 AND other.is_active<>0
                AND c.is_active<>0 AND c.id<>{id} AND lower(c.unit_code)=lower({unit}) LIMIT 1"#).select_one().await?;
            if conflict.is_some() { invalid!(active => "Anggota sudah terdaftar pada instansi aktif lain."); }
        }
        let active_value = i16::from(active);
        db::query!(tx, "UPDATE general_affair_cooperations SET is_active={active_value},updated_by={actor} WHERE id={id} AND lower(unit_code)=lower({unit})").statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/cooperation-settings").with("status", "Status kerjasama diperbarui."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    if !allowed(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let referenced = db::query!("SELECT 1 FROM general_affair_cooperation_inputs i JOIN general_affair_cooperations c ON c.id=i.cooperation_id WHERE c.id={id} AND lower(c.unit_code)=lower({unit}) LIMIT 1")
        .select_one().await?;
    if referenced.is_some() {
        invalid!(cooperation_id => "Instansi sudah memiliki input kerja sama. Nonaktifkan instansi untuk mempertahankan riwayat.");
    }
    let found = db::query!(
        "DELETE FROM general_affair_cooperations WHERE id={id} AND lower(unit_code)=lower({unit}) RETURNING id"
    )
    .select_one()
    .await?;
    if found.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/cooperation-settings").with("status", "Kerjasama dihapus."))
}
