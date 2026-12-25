use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct ConsumerFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(max_length(100))]
    search: Option<String>,
    range: Option<String>,
    submitted: Option<u32>,
    from: Option<String>,
    to: Option<String>,
    #[default = 1]
    #[validate(min_value(1))]
    page: u32,
    #[default = 10]
    #[validate(min_value(10), max_value(100))]
    per_page: u32,
}

pub(crate) async fn require_access(user: &UserRh) -> laravel::Result<()> {
    let id = user.id as i32;
    let row = db::query!(
        r#"SELECT LOWER(BTRIM(COALESCE(position, ''))) IN ('trainee', 'training')
              OR (COALESCE(cuti_status = 'active', false)
                  AND COALESCE((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
                      BETWEEN cuti_start_date AND cuti_end_date, false)) AS denied
           FROM user_rh WHERE id = {id}"#
    )
    .select_one()
    .await?
    .or_abort(403)?;
    if row.try_get::<bool>("denied")? {
        laravel::abort!(403);
    }
    Ok(())
}

pub(crate) async fn permissions(user: &UserRh, unit: &str) -> laravel::Result<(bool, bool)> {
    require_access(user).await?;
    let id = user.id as i32;
    let row = db::query!(
        r#"SELECT LOWER(BTRIM(COALESCE(division, ''))) AS division,
              COALESCE(can_view_all_units = 1, false) AS all_units,
              LOWER(COALESCE(NULLIF(unit_code, ''), 'roxwood')) = LOWER({unit}) AS own_unit
           FROM user_rh WHERE id = {id}"#
    )
    .select_one()
    .await?
    .or_abort(403)?;
    let scoped = row.try_get::<bool>("own_unit")? || row.try_get::<bool>("all_units")?;
    let division: String = row.try_get("division")?;
    let manual = matches!(
        division.as_str(),
        "executive"
            | "devisi executive"
            | "divisi executive"
            | "division executive"
            | "general affair"
            | "devisi general affair"
            | "divisi general affair"
            | "division general affair"
    );
    Ok((
        scoped && manual,
        scoped && !user.role.trim().eq_ignore_ascii_case("staff"),
    ))
}

#[derive(Serialize)]
struct ConsumerMedicOption {
    id: i32,
    name: String,
    position: String,
}

#[derive(Serialize)]
struct ConsumerPackageOption {
    id: i32,
    name: String,
    price: i32,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
    category: String,
}

#[derive(Serialize)]
struct ConsumerTransaction {
    id: i32,
    identity_id: Option<i64>,
    transaction_date: String,
    consumer_id: String,
    legacy_name: Option<String>,
    consumer_name: Option<String>,
    date_of_birth: Option<String>,
    phone_number: Option<String>,
    gender: Option<String>,
    fingerprint: Option<String>,
    job: Option<String>,
    medic_name: String,
    position: String,
    bandage: i32,
    ifaks: i32,
    medicine: i32,
    total_items: i32,
    total_price: i32,
}

#[derive(Serialize)]
struct ConsumerTotals {
    bandage: i64,
    ifaks: i64,
    medicine: i64,
    total_items: i64,
    total_price: i64,
}

fn normalized_identifier(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn consumer_labels(stored: &str, master: Option<&str>) -> (String, Option<String>) {
    let stored = stored.split_whitespace().collect::<Vec<_>>().join(" ");
    let normalized = normalized_identifier(&stored);
    let master = normalized_identifier(master.unwrap_or_default());
    let looks_like_id = (6..=20).contains(&normalized.len()) && normalized.bytes().any(|c| c.is_ascii_alphabetic());
    let identifier = if !master.is_empty() {
        master.clone()
    } else if looks_like_id {
        normalized.clone()
    } else {
        "—".to_owned()
    };
    let legacy =
        (!stored.is_empty() && !looks_like_id && (master.is_empty() || normalized != master)).then_some(stored);
    (identifier, legacy)
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ConsumerFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    require_access(&user).await?;
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let search = filters.search.unwrap_or_default().trim().to_owned();
    let pattern = format!("%{search}%");
    let range = filters.range.unwrap_or_default();
    let range = if matches!(
        range.as_str(),
        "all" | "this_week" | "last_week" | "2_weeks" | "3_weeks" | "custom"
    ) {
        range
    } else {
        String::new()
    };
    let input_from = filters.from.unwrap_or_default().trim().to_owned();
    let input_to = filters.to.unwrap_or_default().trim().to_owned();
    let searched = filters.submitted == Some(1) || !search.is_empty() || !range.is_empty();
    let valid_date = |value: &str| {
        value.is_empty()
            || chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == value)
    };
    let invalid_date = !range.is_empty() && range != "all" && (!valid_date(&input_from) || !valid_date(&input_to));
    let (from, to) = if invalid_date || range.is_empty() || range == "all" {
        (String::new(), String::new())
    } else if range == "custom" {
        (input_from.clone(), input_to.clone())
    } else {
        let week = match range.as_str() {
            "last_week" => "week3",
            "2_weeks" => "week2",
            "3_weeks" => "week1",
            _ => "week4",
        };
        super::date_ranges::calendar_period(week, None, None).await?
    };
    let filter_error = if invalid_date {
        Some("Format tanggal tidak valid. Pilih kembali tanggal awal dan akhir.")
    } else if range == "custom" && (from.is_empty() || to.is_empty()) {
        Some("Rentang Custom memerlukan tanggal awal dan tanggal akhir.")
    } else if !from.is_empty() && !to.is_empty() && from > to {
        Some("Tanggal awal tidak boleh melewati tanggal akhir.")
    } else {
        None
    };
    let show_results = searched && filter_error.is_none();
    let per_page = match filters.per_page {
        25 | 50 | 100 => filters.per_page,
        _ => 10,
    };

    let count = db::query!(
        r#"SELECT COUNT(*)::bigint AS total
           FROM consumer_pharmacy_sales AS sales
           LEFT JOIN identity_master ON identity_master.id = sales.identity_id
           LEFT JOIN consumer_display_profiles AS profiles
             ON profiles.citizen_id = COALESCE(NULLIF(UPPER(regexp_replace(identity_master.citizen_id, '[^A-Za-z0-9]', '', 'g')), ''),
                  CASE WHEN length(regexp_replace(sales.consumer_name, '[^A-Za-z0-9]', '', 'g')) BETWEEN 6 AND 20
                    AND sales.consumer_name ~ '[A-Za-z]'
                  THEN UPPER(regexp_replace(sales.consumer_name, '[^A-Za-z0-9]', '', 'g')) END)
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND {show_results}
             AND ({pattern} = '%%' OR CONCAT_WS(' ', sales.consumer_name, identity_master.citizen_id,
                  profiles.name, profiles.phone_number, profiles.fingerprint, profiles.job,
                  sales.medic_name, sales.medic_jabatan) ILIKE {pattern})
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let total: i64 = count.try_get("total")?;
    let page_count = ((total + per_page as i64 - 1) / per_page as i64).max(1);
    let page = (filters.page as i64).clamp(1, page_count);
    let offset = (page - 1) * per_page as i64;

    let totals_row = db::query!(
        r#"SELECT COALESCE(SUM(sales.qty_bandage), 0)::bigint AS bandage,
                  COALESCE(SUM(sales.qty_ifaks), 0)::bigint AS ifaks,
                  COALESCE(SUM(sales.qty_painkiller), 0)::bigint AS medicine,
                  COALESCE(SUM(sales.qty_bandage + sales.qty_ifaks + sales.qty_painkiller), 0)::bigint AS total_items,
                  COALESCE(SUM(sales.price), 0)::bigint AS total_price
           FROM consumer_pharmacy_sales AS sales
           LEFT JOIN identity_master ON identity_master.id = sales.identity_id
           LEFT JOIN consumer_display_profiles AS profiles
             ON profiles.citizen_id = COALESCE(NULLIF(UPPER(regexp_replace(identity_master.citizen_id, '[^A-Za-z0-9]', '', 'g')), ''),
                  CASE WHEN length(regexp_replace(sales.consumer_name, '[^A-Za-z0-9]', '', 'g')) BETWEEN 6 AND 20
                    AND sales.consumer_name ~ '[A-Za-z]'
                  THEN UPPER(regexp_replace(sales.consumer_name, '[^A-Za-z0-9]', '', 'g')) END)
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND {show_results}
             AND ({pattern} = '%%' OR CONCAT_WS(' ', sales.consumer_name, identity_master.citizen_id,
                  profiles.name, profiles.phone_number, profiles.fingerprint, profiles.job,
                  sales.medic_name, sales.medic_jabatan) ILIKE {pattern})
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let totals = ConsumerTotals {
        bandage: totals_row.try_get("bandage")?,
        ifaks: totals_row.try_get("ifaks")?,
        medicine: totals_row.try_get("medicine")?,
        total_items: totals_row.try_get("total_items")?,
        total_price: totals_row.try_get("total_price")?,
    };

    let rows = db::query!(
        r#"SELECT sales.id,sales.identity_id::bigint AS identity_id,
                  TO_CHAR(sales.created_at, 'DD Mon YYYY HH24:MI') AS transaction_date,
                  sales.consumer_name AS stored_name, identity_master.citizen_id AS master_citizen_id,
                  profiles.name AS consumer_name,
                  TO_CHAR(profiles.date_of_birth, 'YYYY-MM-DD') AS date_of_birth,
                  profiles.phone_number,
                  profiles.gender,
                  profiles.fingerprint,
                  profiles.job,
                  COALESCE(NULLIF(BTRIM(medic.full_name), ''), sales.medic_name) AS medic_name,
                  sales.medic_jabatan AS position,
                  sales.qty_bandage AS bandage,
                  sales.qty_ifaks AS ifaks,
                  sales.qty_painkiller AS medicine,
                  (sales.qty_bandage + sales.qty_ifaks + sales.qty_painkiller)::integer AS total_items,
                  sales.price AS total_price
           FROM consumer_pharmacy_sales AS sales
           LEFT JOIN identity_master ON identity_master.id = sales.identity_id
           LEFT JOIN consumer_display_profiles AS profiles
             ON profiles.citizen_id = COALESCE(NULLIF(UPPER(regexp_replace(identity_master.citizen_id, '[^A-Za-z0-9]', '', 'g')), ''),
                  CASE WHEN length(regexp_replace(sales.consumer_name, '[^A-Za-z0-9]', '', 'g')) BETWEEN 6 AND 20
                    AND sales.consumer_name ~ '[A-Za-z]'
                  THEN UPPER(regexp_replace(sales.consumer_name, '[^A-Za-z0-9]', '', 'g')) END)
           LEFT JOIN user_rh AS medic ON medic.id = sales.medic_user_id
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND {show_results}
             AND ({pattern} = '%%' OR CONCAT_WS(' ', sales.consumer_name, identity_master.citizen_id,
                  profiles.name, profiles.phone_number, profiles.fingerprint, profiles.job,
                  sales.medic_name, sales.medic_jabatan) ILIKE {pattern})
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))
           ORDER BY sales.created_at DESC, sales.id DESC
           LIMIT {per_page} OFFSET {offset}"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        let stored_name: String = row.try_get("stored_name")?;
        let master_citizen_id: Option<String> = row.try_get("master_citizen_id")?;
        let (consumer_id, legacy_name) = consumer_labels(&stored_name, master_citizen_id.as_deref());
        Ok(ConsumerTransaction {
            id: row.try_get("id")?,
            identity_id: row.try_get("identity_id")?,
            transaction_date: row.try_get("transaction_date")?,
            consumer_id,
            legacy_name,
            consumer_name: row.try_get("consumer_name")?,
            date_of_birth: row.try_get("date_of_birth")?,
            phone_number: row.try_get("phone_number")?,
            gender: row.try_get("gender")?,
            fingerprint: row.try_get("fingerprint")?,
            job: row.try_get("job")?,
            medic_name: row.try_get("medic_name")?,
            position: row.try_get("position")?,
            bandage: row.try_get("bandage")?,
            ifaks: row.try_get("ifaks")?,
            medicine: row.try_get("medicine")?,
            total_items: row.try_get("total_items")?,
            total_price: row.try_get("total_price")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let (can_manual, can_import) = permissions(&user, &unit).await?;
    let mut medics = Vec::new();
    let mut packages = Vec::new();
    if can_manual || can_import {
        let rows = db::query!(
            r#"SELECT id, full_name, position FROM user_rh
            WHERE is_active = 1 AND LOWER(unit_code) = LOWER({unit})
              AND position IN ('general_practitioner', 'specialist', 'paramedic', 'co_asst', 'trainee')
            ORDER BY full_name"#
        )
        .select()
        .await?;
        for row in rows {
            medics.push(ConsumerMedicOption {
                id: row.try_get("id")?,
                name: row.try_get("full_name")?,
                position: row.try_get("position")?,
            });
        }
        let rows = db::query!(
            r#"SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty,
                CASE WHEN UPPER(BTRIM(name)) ~ '^PAKET[[:space:]]+[A-Z]+([[:space:]]|$)' THEN 'bundle'
                     WHEN bandage_qty > 0 AND ifaks_qty = 0 AND painkiller_qty = 0 THEN 'bandage'
                     WHEN ifaks_qty > 0 AND bandage_qty = 0 AND painkiller_qty = 0 THEN 'ifaks'
                     WHEN painkiller_qty > 0 AND bandage_qty = 0 AND ifaks_qty = 0 THEN 'painkiller'
                     ELSE 'other' END AS category FROM packages
            WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit}) ORDER BY name"#
        )
        .select()
        .await?;
        for row in rows {
            packages.push(ConsumerPackageOption {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                price: row.try_get("price")?,
                bandage_qty: row.try_get("bandage_qty")?,
                ifaks_qty: row.try_get("ifaks_qty")?,
                painkiller_qty: row.try_get("painkiller_qty")?,
                category: row.try_get("category")?,
            });
        }
    }
    let today_row =
        db::query!(r#"SELECT TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD') AS today"#)
            .select_one()
            .await?
            .or_abort(500)?;
    let today: String = today_row.try_get("today")?;

    let manual_farmasi_token = if can_manual {
        let key = format!("manual_farmasi_token_{}_{unit}", user.id);
        Some(match session.get::<String>(&key) {
            Some(token) => token,
            None => {
                let mut bytes = [0u8; 32];
                getrandom::fill(&mut bytes).map_err(|_| laravel::Error::msg("Token transaksi tidak dapat dibuat."))?;
                let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                session.put(&key, &token);
                token
            }
        })
    } else {
        None
    };
    Ok(inertia::render(
        "Consumers",
        props! {
            transactions => rows,
            totals => totals,
            search => search,
            from => from,
            to => to,
            page,
            per_page,
            total,
            page_count,
            unit,
            can_choose_unit,
            can_manual,
            manual_farmasi_token,
            can_import,
            can_sync_profiles => user.is_programmer_roxwood() && user.id == 5,
            range,
            searched,
            filter_error,
            medics,
            packages,
            today,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileBatch {
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
    before: Option<i64>,
    #[validate(one_of("missing", "all"))]
    mode: String,
}

pub async fn sync_profiles(
    Authenticated(user): Authenticated<UserRh>,
    Valid(input): Valid<ProfileBatch>,
) -> laravel::Result<Json<serde_json::Value>> {
    use super::pharmacy_summary::{MdtLookupError, lookup_mdt_citizen, save_consumer_profile};
    use serde_json::json;
    require_access(&user).await?;
    let unit = crate::http::unit_scope::hospital();
    if user.id != 5 || !user.is_programmer_roxwood() || input.unit != unit {
        laravel::abort!(403);
    }
    if std::env::var("MDT_API_TOKEN").unwrap_or_default().trim().is_empty() {
        return Ok(Json(
            json!({"error": "Akses API MDT untuk rumah sakit ini belum dikonfigurasi."}),
        ));
    }
    static SYNC: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_guard) = SYNC.try_lock() else {
        return Ok(Json(
            json!({"error": "Sinkronisasi sedang berjalan. Coba lagi setelah selesai."}),
        ));
    };
    let before = input.before.unwrap_or(i64::MAX);
    let missing = input.mode == "missing";
    let rows = db::query!(
        r#"WITH buyers AS (
            SELECT upper(btrim(coalesce(nullif(i.citizen_id,''), s.consumer_name))) AS citizen,
                   max(s.id)::bigint AS latest
            FROM sales s LEFT JOIN identity_master i ON i.id=s.identity_id
            WHERE lower(coalesce(s.unit_code,'roxwood'))={unit}
            GROUP BY 1
        ) SELECT citizen, latest FROM buyers b
        LEFT JOIN consumer_profiles p ON p.citizen_id=b.citizen
        WHERE latest < {before} AND length(citizen) BETWEEN 6 AND 20
          AND citizen ~ '^[A-Z0-9]+$' AND citizen ~ '[A-Z]'
          AND (NOT {missing} OR nullif(btrim(p.name),'') IS NULL OR p.date_of_birth IS NULL
               OR nullif(btrim(p.phone_number),'') IS NULL OR nullif(btrim(p.gender),'') IS NULL
               OR nullif(btrim(p.fingerprint),'') IS NULL OR nullif(btrim(p.job),'') IS NULL)
        ORDER BY latest DESC LIMIT 6"#
    )
    .select()
    .await?;
    let mut synced = 0;
    let mut absent = 0;
    let mut cursor = None;
    let mut error = None;
    for row in rows.iter().take(5) {
        let citizen: String = row.try_get("citizen")?;
        let result = tokio::time::timeout(std::time::Duration::from_secs(8), lookup_mdt_citizen(&citizen)).await;
        match result {
            Ok(Ok(Some(profile))) => {
                save_consumer_profile(&citizen, &profile).await?;
                synced += 1;
            }
            Ok(Ok(None)) => absent += 1,
            Ok(Err(MdtLookupError::AuthenticationRequired)) => {
                error = Some("Akses MDT ditolak. Periksa otorisasi API rumah sakit ini.");
                break;
            }
            _ => {
                error = Some("MDT tidak dapat dihubungi. Coba lagi nanti.");
                break;
            }
        }
        cursor = Some(row.try_get::<i64>("latest")?);
    }
    Ok(Json(json!({"synced": synced, "absent": absent, "error": error,
                   "next": if rows.len() > 5 || error.is_some() { cursor } else { None }})))
}

#[laravel::input]
#[validate(authenticated)]
pub struct VisibleProfile {
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
    #[validate(required)]
    citizen_id: String,
    #[validate(required)]
    name: String,
    gender: Option<String>,
    birth_date: Option<String>,
    phone_number: Option<String>,
    fingerprint: Option<String>,
    job: Option<String>,
}

pub async fn sync_visible_profile(
    Authenticated(user): Authenticated<UserRh>,
    Valid(input): Valid<VisibleProfile>,
) -> laravel::Result<Json<serde_json::Value>> {
    require_access(&user).await?;
    if user.id != 5
        || !user.is_programmer_roxwood()
        || input.unit != "roxwood"
        || crate::http::unit_scope::hospital() != "roxwood"
    {
        laravel::abort!(403);
    }
    persist_visible_profile(input).await
}

pub async fn personal_profile(
    Authenticated(user): Authenticated<UserRh>,
    Valid(input): Valid<VisibleProfile>,
) -> laravel::Result<Json<serde_json::Value>> {
    use laravel::rate_limit::{self, Limit};
    require_access(&user).await?;
    let unit = crate::http::unit_scope::hospital();
    if input.unit != unit || user.is_active != 1 || user.is_verified != 1 || user.unit_code.as_deref() != Some(unit) {
        laravel::abort!(403);
    }
    let key = format!("mdt-personal:{unit}:{}", user.id);
    let limit = Limit::per_minute(20);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let saved = persist_visible_profile(input).await?;
    eprintln!("MDT personal profile saved unit={unit} actor={}", user.id);
    Ok(saved)
}

async fn persist_visible_profile(input: VisibleProfile) -> laravel::Result<Json<serde_json::Value>> {
    use super::pharmacy_summary::{MdtProfile, normalize_mdt_birth_date, save_consumer_profile};
    let id = input.citizen_id.trim().to_ascii_uppercase();
    let clean = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let p = MdtProfile {
        name: clean(Some(input.name)),
        gender: clean(input.gender),
        phone_number: clean(input.phone_number),
        birth_date: clean(input.birth_date),
        fingerprint: clean(input.fingerprint),
        job: clean(input.job),
    };
    if !(6..=20).contains(&id.len())
        || !id.bytes().all(|b| b.is_ascii_alphanumeric())
        || !id.bytes().any(|b| b.is_ascii_alphabetic())
        || p.name.is_none()
        || [
            (&p.name, 150),
            (&p.gender, 20),
            (&p.phone_number, 32),
            (&p.fingerprint, 64),
            (&p.job, 100),
        ]
        .iter()
        .any(|(v, n)| {
            v.as_ref()
                .is_some_and(|s| s.chars().count() > *n || s.chars().any(char::is_control))
        })
        || p.birth_date
            .as_deref()
            .is_some_and(|d| normalize_mdt_birth_date(d).as_deref() != Some(d))
    {
        laravel::abort!(422);
    }
    save_consumer_profile(&id, &p).await?;
    Ok(Json(serde_json::json!({"saved": true})))
}

#[derive(Serialize)]
struct MissingBuyer {
    citizen_id: String,
    purchases: i64,
    latest: String,
    empty_name: bool,
    seller: String,
    items: String,
    result: Option<String>,
    reviewer: Option<String>,
    checked: Option<String>,
}

pub async fn missing_profiles(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ConsumerFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    require_access(&user).await?;
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false).await?;
    let buyers = db::query!(
        r#"WITH purchases AS (
            SELECT UPPER(COALESCE(NULLIF(BTRIM(i.citizen_id), ''), BTRIM(s.consumer_name))) AS cid,
                   s.id,s.created_at,s.medic_name,s.package_name,s.qty_bandage,s.qty_ifaks,s.qty_painkiller
            FROM pharmacy_summary_sales s
            LEFT JOIN identity_master i ON i.id=s.identity_id
            WHERE LOWER(COALESCE(s.unit_code,'roxwood'))={unit}
        ), latest AS (
            SELECT DISTINCT ON (cid) *, COUNT(*) OVER (PARTITION BY cid) AS purchases
            FROM purchases ORDER BY cid,created_at DESC NULLS LAST,id DESC
        )
        SELECT b.cid,b.purchases,TO_CHAR(b.created_at,'DD Mon YYYY HH24:MI') AS latest,
               p.citizen_id IS NOT NULL AS empty_name,coalesce(b.medic_name,'—') AS seller,
               concat_ws(' · ',nullif(trim(b.package_name),''),nullif(concat_ws(', ',
                 CASE WHEN b.qty_bandage>0 THEN b.qty_bandage||' Bandage' END,
                 CASE WHEN b.qty_ifaks>0 THEN b.qty_ifaks||' IFAKS' END,
                 CASE WHEN b.qty_painkiller>0 THEN b.qty_painkiller||' Painkiller' END),'')) AS items,
               c.result,u.full_name AS reviewer,to_char(c.checked_at AT TIME ZONE 'Asia/Jakarta','DD Mon YYYY HH24:MI') AS checked
        FROM latest b LEFT JOIN consumer_profiles p ON p.citizen_id=b.cid
        LEFT JOIN consumer_mdt_checks c ON c.citizen_id=b.cid AND c.unit_code={unit}
        LEFT JOIN user_rh u ON u.id=c.checked_by AND lower(coalesce(u.unit_code,'roxwood'))={unit}
        WHERE length(b.cid) BETWEEN 6 AND 20 AND b.cid ~ '^[A-Z0-9]+$' AND b.cid ~ '[A-Z]'
          AND NULLIF(BTRIM(p.name),'') IS NULL
        ORDER BY b.created_at DESC NULLS LAST, b.cid"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| Ok(MissingBuyer {
        citizen_id: row.try_get("cid")?,
        purchases: row.try_get("purchases")?,
        latest: row.try_get::<Option<String>>("latest")?.unwrap_or_default(),
        empty_name: row.try_get("empty_name")?,
        seller: row.try_get("seller")?,
        items: row.try_get("items")?,
        result: row.try_get("result")?,
        reviewer: row.try_get("reviewer")?,
        checked: row.try_get("checked")?,
    }))
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "MissingConsumerProfiles",
        props! {
            buyers => buyers,
            can_sync => unit == "roxwood" && user.id == 5 && user.is_programmer_roxwood(),
            unit => unit,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct MissingCheck {
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
    #[validate(required, max_length(20))]
    citizen_id: String,
    #[validate(required, one_of("empty", "verified", "retry"))]
    result: String,
}

pub async fn check_missing(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(input): Valid<MissingCheck>,
) -> laravel::Result<Json<serde_json::Value>> {
    require_access(&user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, Some(&input.unit), &session, false).await?;
    let cid = input.citizen_id.trim().to_ascii_uppercase();
    let actor = user.id as i32;
    let result = input.result;
    let automatic = result == "empty";
    if automatic && (actor != 5 || !user.is_programmer_roxwood() || unit != "roxwood") {
        laravel::abort!(403);
    }
    let saved = db::query!(
        r#"INSERT INTO consumer_mdt_checks(unit_code,citizen_id,result,checked_by)
        SELECT {unit},{cid},{result},{actor}
        WHERE length({cid}::text) BETWEEN 6 AND 20 AND {cid} ~ '^[A-Z0-9]+$' AND {cid} ~ '[A-Z]'
        AND NOT EXISTS(SELECT FROM consumer_profiles WHERE citizen_id={cid} AND nullif(trim(name),'') IS NOT NULL)
        AND (({automatic} AND EXISTS(SELECT FROM pharmacy_mdt_requests WHERE citizen_id={cid}
            AND requested_by=5 AND claimed_at>now()-interval '40 seconds'))
          OR (NOT {automatic} AND EXISTS(SELECT FROM pharmacy_summary_sales s
            LEFT JOIN identity_master i ON i.id=s.identity_id
            WHERE lower(coalesce(s.unit_code,'roxwood'))={unit}
              AND upper(coalesce(nullif(trim(i.citizen_id),''),trim(s.consumer_name)))={cid})))
        ON CONFLICT(unit_code,citizen_id) DO UPDATE SET result=excluded.result,
            checked_by=excluded.checked_by,checked_at=now()
        WHERE NOT {automatic} OR consumer_mdt_checks.result<>'verified'
        RETURNING citizen_id"#
    )
    .select_one()
    .await?;
    if saved.is_none() {
        laravel::abort!(409);
    }
    Ok(Json(serde_json::json!({"saved": true})))
}
