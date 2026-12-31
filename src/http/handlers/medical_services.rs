use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, Query, Redirect, Request, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::promotion_requirements::can_manage;
use crate::models::UserRh;

#[laravel::query]
pub struct ServiceFilters {
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreService {
    #[validate(
        required,
        one_of("Pingsan", "Treatment", "Surat", "Operasi", "Rawat Inap", "Kematian", "Plastik")
    )]
    service_type: String,
    #[validate(required, max_length(40))]
    service_detail: String,
    #[validate(one_of("Ringan", "Sedang", "Berat"))]
    operasi_tingkat: Option<String>,
    #[validate(max_length(100))]
    patient_name: Option<String>,
    #[validate(max_length(4))]
    location: Option<String>,
    #[validate(min_value(1), max_value(365))]
    qty: Option<i32>,
    #[validate(one_of("cash", "billing"))]
    payment_type: Option<String>,
    #[serde(default)]
    #[validate(max_items(8))]
    meds: Vec<String>,
    #[serde(default)]
    is_gunshot: bool,
    dpjp: Option<i32>,
    #[serde(default)]
    #[validate(max_items(20))]
    team: Vec<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteServices {
    #[validate(required, max_items(100))]
    ids: Vec<i32>,
    #[validate(required, min_length(5), max_length(500))]
    reason: String,
}

#[derive(Serialize)]
struct Rate {
    code: String,
    minimum: i32,
    maximum: i32,
}
#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: Option<String>,
}
#[derive(Serialize)]
struct Sale {
    id: i32,
    time: String,
    service: String,
    detail: String,
    patient: Option<String>,
    payment: Option<String>,
    total: i32,
    cash: Option<i32>,
    billing: Option<i32>,
}
#[derive(Serialize)]
struct ItemCount {
    name: String,
    count: i64,
}

const AREAS: [(&str, &str); 8] = [
    ("Head", "Gauze"),
    ("Body", "Gauze"),
    ("Left Arm", "Iodine"),
    ("Right Arm", "Iodine"),
    ("Left Leg", "Syringe"),
    ("Right Leg", "Syringe"),
    ("Left Foot", "Syringe"),
    ("Right Foot", "Syringe"),
];

fn position_label(position: Option<&str>) -> String {
    match position.map(super::promotion_requests::normalize_position).as_deref() {
        Some("trainee") => "Trainee".into(),
        Some("paramedic") => "Paramedic".into(),
        Some("co_asst") => "Co. Asst".into(),
        Some("general_practitioner") => "Dokter Umum".into(),
        Some("specialist") => "Dokter Spesialis".into(),
        Some("") | None => "-".into(),
        _ => position.unwrap_or("-").into(),
    }
}

fn rate_code(kind: &str, detail: &str) -> Option<&'static str> {
    match (kind, detail) {
        ("Pingsan", "RS") => Some("PP_RS"),
        ("Pingsan", "Paleto") => Some("PP_PALETO"),
        ("Pingsan", "Gunung/Laut") => Some("PP_GUNUNG"),
        ("Pingsan", "Zona Perang") => Some("PP_PERANG"),
        ("Pingsan", "UFC") => Some("PP_UFC"),
        ("Treatment", "RS") => Some("TR_RS"),
        ("Treatment", "Luar") => Some("TR_LUAR"),
        ("Surat", "Kesehatan") => Some("SK_KES"),
        ("Surat", "Psikologi") => Some("SK_PSI"),
        ("Operasi", "Besar") => Some("OP_BESAR"),
        ("Operasi", "Kecil") => Some("OP_KECIL"),
        ("Rawat Inap", "Reguler") => Some("RI_REG"),
        ("Rawat Inap", "VIP") => Some("RI_VIP"),
        ("Kematian", "Pemakaman") => Some("PEMAKAMAN"),
        ("Kematian", "Kremasi") => Some("KREMASI"),
        ("Plastik", "Operasi Plastik") => Some("PLASTIK"),
        _ => None,
    }
}

struct ServicePrice {
    base: i32,
    medicine_rate: i32,
    total: i32,
}

async fn ensure_available(user: &UserRh) -> laravel::Result<()> {
    let id = user.id as i32;
    let row = db::query!(
        "SELECT coalesce(cuti_status='active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
          BETWEEN cuti_start_date AND cuti_end_date,false) AS on_leave FROM user_rh WHERE id={id}"
    )
    .select_one()
    .await?
    .unwrap();
    if row.try_get::<bool>("on_leave")? {
        laravel::abort!(403);
    }
    Ok(())
}

async fn regulation_price(code: &str, operation_level: Option<&str>) -> laravel::Result<i32> {
    let operation = operation_level.is_some();
    let row = db::query!(
        "SELECT price_min,CASE WHEN {operation} AND price_max >= price_min THEN price_max
         WHEN price_type='RANGE' THEN price_max ELSE price_min END AS maximum
         FROM medical_regulations WHERE code={code} AND is_active=1"
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        invalid!(service_detail => "Tarif regulasi tidak tersedia.");
    };
    let minimum: i32 = row.try_get("price_min")?;
    let maximum: i32 = row.try_get("maximum")?;
    if minimum < 0 || maximum < minimum {
        invalid!(service_detail => "Rentang tarif regulasi tidak valid.");
    }
    if minimum == maximum {
        return Ok(minimum);
    }
    let step = (maximum - minimum) / 3;
    let (low, high) = match operation_level {
        Some("Ringan") => (minimum, minimum + step),
        Some("Sedang") if step > 0 => (minimum + step + 1, minimum + step * 2),
        Some("Berat") if minimum + step * 2 < maximum => (minimum + step * 2 + 1, maximum),
        Some(_) => invalid!(operasi_tingkat => "Rentang tarif tidak mencukupi untuk tingkat operasi."),
        None => (minimum, maximum),
    };
    let price = db::query!(
        "SELECT ({low}::bigint + floor(random() * ({high}::bigint - {low}::bigint + 1))::bigint)::integer AS price"
    )
    .select_one()
    .await?
    .unwrap();
    Ok(price.try_get("price")?)
}

async fn service_price(form: &StoreService) -> laravel::Result<ServicePrice> {
    let Some(code) = rate_code(&form.service_type, &form.service_detail) else {
        invalid!(service_detail => "Detail layanan tidak sesuai jenis layanan.");
    };
    let operation = form.service_type == "Operasi";
    if operation && form.operasi_tingkat.is_none() {
        invalid!(operasi_tingkat => "Tingkat operasi wajib dipilih.");
    }
    let treatment = matches!(form.service_type.as_str(), "Pingsan" | "Treatment");
    if !treatment && !form.meds.is_empty() {
        invalid!(meds => "Obat hanya untuk Pingsan dan Treatment.");
    }
    let mut unique = std::collections::HashSet::new();
    if form
        .meds
        .iter()
        .any(|area| !AREAS.iter().any(|(name, _)| area == name) || !unique.insert(area))
    {
        invalid!(meds => "Area obat tidak valid atau berulang.");
    }
    let base = if code == "PLASTIK" {
        20280
    } else {
        regulation_price(
            code,
            if operation {
                form.operasi_tingkat.as_deref()
            } else {
                None
            },
        )
        .await?
    };
    let medicine_rate = if treatment && !form.meds.is_empty() {
        regulation_price(
            if form.is_gunshot {
                "BLEEDING_PELURU"
            } else {
                "BLEEDING_OBAT"
            },
            None,
        )
        .await?
    } else {
        0
    };
    let qty = if form.service_type == "Rawat Inap" {
        form.qty.unwrap_or(1)
    } else {
        1
    };
    let total = i64::from(base) * i64::from(qty) + i64::from(medicine_rate) * form.meds.len() as i64;
    if total <= 0 || total > i64::from(i32::MAX) {
        invalid!(service_detail => "Total tarif tidak valid.");
    }
    Ok(ServicePrice {
        base,
        medicine_rate,
        total: total as i32,
    })
}

pub async fn preview(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<StoreService>,
) -> laravel::Result<Json<serde_json::Value>> {
    ensure_available(&user).await?;
    let price = service_price(&form).await?;
    Ok(Json(serde_json::json!({
        "base": price.base,
        "medicine_rate": price.medicine_rate,
        "total": price.total
    })))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ServiceFilters>,
) -> laravel::Result<Page> {
    ensure_available(&user).await?;
    let range = filters.range.unwrap_or_else(|| "week4".into());
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let from = if range == "custom" { filters.from } else { None };
    let to = if range == "custom" { filters.to } else { None };
    let window = db::query!(
        r#"WITH clock AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today)
      SELECT coalesce({from}::date, CASE {range} WHEN 'today' THEN today WHEN 'yesterday' THEN today-1
        WHEN 'last7' THEN today-6 WHEN 'month1' THEN date_trunc('month',today)::date
        WHEN 'week1' THEN date_trunc('week',today)::date-21
        WHEN 'week2' THEN date_trunc('week',today)::date-14 WHEN 'week3' THEN date_trunc('week',today)::date-7
        ELSE date_trunc('week',today)::date END)::text AS first,
        coalesce({to}::date, CASE {range} WHEN 'yesterday' THEN today-1
        WHEN 'week1' THEN date_trunc('week',today)::date-15 WHEN 'week2' THEN date_trunc('week',today)::date-8
        WHEN 'week3' THEN date_trunc('week',today)::date-1 WHEN 'week4' THEN date_trunc('week',today)::date+6
        WHEN 'month1' THEN (date_trunc('month',today)+interval '1 month')::date-1 ELSE today END)::text AS last FROM clock"#
    )
    .select_one()
    .await?
    .unwrap();
    let from: String = window.try_get("first")?;
    let to: String = window.try_get("last")?;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let rates =
        db::query!("SELECT code,price_min,CASE WHEN price_type='RANGE' THEN price_max ELSE price_min END AS maximum FROM medical_regulations WHERE is_active=1")
            .select()
            .await?
            .into_iter()
            .map(|r| -> laravel::Result<Rate> {
                Ok(Rate {
                    code: r.try_get("code")?,
                    minimum: r.try_get("price_min")?,
                    maximum: r.try_get("maximum")?,
                })
            })
            .collect::<laravel::Result<Vec<_>>>()?;
    let medics = db::query!(
        r#"SELECT id,full_name,position FROM user_rh WHERE is_active=1
        AND lower(trim(position)) IN
        ('trainee','training','paramedic','co_asst','(co.ast)','(co. ast)','co.ast','co. ast',
         'co asst','co. asst','co-ass','coasst','general_practitioner','dokter umum','dr umum',
         'general practitioner','gp','specialist','dokter spesialis','dr spesialis','specialist doctor')
        ORDER BY lower(full_name),id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Medic> {
        let position: Option<String> = r.try_get("position")?;
        Ok(Medic {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            position: position.as_deref().map(super::promotion_requests::normalize_position),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let actor = user.id as i32;
    let sales = db::query!(
        r#"SELECT s.id,s.created_at::text AS time,s.service_type,s.service_detail,s.patient_name,
        CASE WHEN t.member_role='doctor' AND coalesce(s.billing_amount,0)>0 AND coalesce(s.cash_amount,0)>0
             THEN 'cash + billing' WHEN t.member_role='team' THEN 'cash' ELSE s.payment_type END AS payment_type,
        CASE WHEN t.member_role='doctor' THEN coalesce(s.billing_amount,0)+t.share_amount
             WHEN t.member_role='team' THEN t.share_amount ELSE s.total END AS total,
        CASE WHEN t.member_role='doctor' OR t.member_role='team' THEN t.share_amount
             WHEN s.payment_type='cash' THEN s.total ELSE 0 END AS cash_amount,
        CASE WHEN t.member_role='doctor' THEN coalesce(s.billing_amount,0)
             WHEN t.member_role='team' THEN 0 WHEN s.payment_type='billing' THEN s.total ELSE 0 END AS billing_amount
        FROM visible_ems_sales s LEFT JOIN ems_service_team_members t ON t.sale_id=s.id AND t.user_id={actor}
        WHERE ((t.user_id IS NOT NULL) OR (lower(coalesce(s.unit_code,'roxwood'))=lower({unit})
             AND s.medic_name={user.full_name}
             AND NOT EXISTS (SELECT 1 FROM ems_service_team_members m WHERE m.sale_id=s.id)))
        AND s.created_at >= {from}::date AND s.created_at < {to}::date+1 ORDER BY s.created_at DESC,s.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Sale> {
        Ok(Sale {
            id: r.try_get("id")?,
            time: r.try_get("time")?,
            service: r.try_get("service_type")?,
            detail: r.try_get("service_detail")?,
            patient: r.try_get("patient_name")?,
            payment: r.try_get("payment_type")?,
            total: r.try_get("total")?,
            cash: r.try_get("cash_amount")?,
            billing: r.try_get("billing_amount")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let items = db::query!(
        r#"SELECT item,count(*)::bigint AS count FROM visible_ems_sales ems_sales
      CROSS JOIN LATERAL (VALUES ('Bandage'),('P3K'),('Gauze'),('Iodine'),('Syringe')) v(item)
      WHERE created_at >= {from}::date
      AND created_at < {to}::date+1
      AND (EXISTS (SELECT 1 FROM ems_service_team_members m WHERE m.sale_id=ems_sales.id AND m.user_id={actor})
        OR (lower(coalesce(unit_code,'roxwood'))=lower({unit}) AND medic_name={user.full_name}
          AND NOT EXISTS (SELECT 1 FROM ems_service_team_members m WHERE m.sale_id=ems_sales.id)))
      AND coalesce(medicine_usage,'') ILIKE '%'||item||'%'
      GROUP BY item ORDER BY item"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<ItemCount> {
        Ok(ItemCount {
            name: r.try_get("item")?,
            count: r.try_get("count")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "MedicalServices",
        props! { rates, medics, sales, items, range, from, to, can_delete => can_manage(&user) },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<StoreService>,
) -> laravel::Result<Redirect> {
    save_service(&user, form).await
}

async fn save_service(user: &UserRh, form: StoreService) -> laravel::Result<Redirect> {
    ensure_available(user).await?;
    let is_treatment = matches!(form.service_type.as_str(), "Pingsan" | "Treatment");
    let operation = form.service_type == "Operasi";
    let price = service_price(&form).await?;
    let location = if matches!(
        form.service_type.as_str(),
        "Operasi" | "Plastik" | "Surat" | "Rawat Inap"
    ) || (is_treatment && form.service_detail == "RS")
    {
        Some("4017".to_string())
    } else {
        form.location
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| (is_treatment || form.service_type == "Surat").then(|| "4017".to_owned()))
    };
    if location
        .as_deref()
        .is_some_and(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        invalid!(location => "Koordinat harus berupa maksimal 4 digit angka.");
    }
    let qty = if form.service_type == "Rawat Inap" {
        form.qty.unwrap_or(1)
    } else {
        1
    };
    let payment = match form.service_type.as_str() {
        "Operasi" | "Rawat Inap" => "billing",
        "Kematian" | "Plastik" => form.payment_type.as_deref().unwrap_or("cash"),
        _ => "cash",
    };
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let base = price.base;
    let total = price.total;
    let usage_items = form
        .meds
        .iter()
        .filter_map(|area| {
            AREAS
                .iter()
                .find(|(a, _)| a == area)
                .map(|(_, med)| format!("{area} ({med})"))
        })
        .collect::<Vec<_>>();
    let mut usage = match form.service_type.as_str() {
        "Pingsan" => "P3K".to_owned(),
        "Treatment" => "Bandage 1 pcs".to_owned(),
        _ => String::new(),
    };
    if form.is_gunshot && is_treatment {
        usage.push_str(" (Luka Tembak)");
    }
    if !usage_items.is_empty() {
        if form.service_type == "Pingsan" {
            usage = if form.is_gunshot {
                "P3K + Obat (Luka Tembak)".into()
            } else {
                "P3K + Obat".into()
            };
        }
        usage.push_str(", ");
        usage.push_str(&usage_items.join(", "));
        if form.is_gunshot {
            usage.push_str(" [Peluru]");
        }
    }
    let usage = if usage.is_empty() { None } else { Some(usage) };
    if operation && form.dpjp.is_none() {
        invalid!(dpjp => "DPJP wajib dipilih.");
    }
    let actor = user.id as i32;
    let result = db::transaction(async |tx| {
        let actor_position = db::query!(tx,"SELECT position FROM user_rh WHERE id={actor}")
            .select_one().await?.unwrap().try_get::<Option<String>>("position")?;
        let actor_label = position_label(actor_position.as_deref());
        let mut members = Vec::new();
        if operation {
            let doctor = form.dpjp.unwrap();
            let mut ids = std::collections::HashSet::new();
            for id in std::iter::once(doctor).chain(form.team.iter().copied()) {
                if !ids.insert(id) { return Ok(None); }
                let row = db::query!(tx,r#"SELECT id,position,full_name FROM user_rh WHERE id={id} AND is_active=1
                  AND lower(trim(position)) IN ('trainee','training','paramedic','co_asst','(co.ast)','(co. ast)',
                  'co.ast','co. ast','co asst','co. asst','co-ass','coasst','general_practitioner','dokter umum',
                  'dr umum','general practitioner','gp','specialist','dokter spesialis','dr spesialis','specialist doctor')"#).select_one().await?;
                let Some(row) = row else { return Ok(None); };
                let position: Option<String> = row.try_get("position")?;
                let normalized = position.as_deref().map(super::promotion_requests::normalize_position);
                if id == doctor && !matches!(normalized.as_deref(),Some("co_asst"|"general_practitioner"|"specialist")) { return Ok(None); }
                members.push((id, row.try_get::<String>("full_name")?));
            }
        }
        if operation || form.service_type == "Plastik" {
            let mut allocations = Vec::new();
            if operation {
                let billing = total / 2;
                let cash = total - billing;
                let doctor_share = cash / 2;
                let per_team = (cash - doctor_share).checked_div(form.team.len() as i32).unwrap_or(0);
                let (doctor_id, doctor) = &members[0];
                allocations.push((doctor.clone(), "DPJP".to_owned(), "billing", billing, Some("Billing Operasi"), Some((*doctor_id,"doctor",0))));
                allocations.push((doctor.clone(), "DPJP".to_owned(), "cash", doctor_share, Some("Jasa Dokter Operasi"), Some((*doctor_id,"doctor",doctor_share))));
                for (id, name) in members.iter().skip(1) {
                    allocations.push((name.clone(), "Tim Operasi".to_owned(), "cash", per_team, Some("Jasa Tim Operasi"), Some((*id,"team",per_team))));
                }
            } else {
                allocations.push((user.full_name.clone(), actor_label.clone(), "cash", total / 2, None, Some((actor,"recorder",total / 2))));
                allocations.push((user.full_name.clone(), actor_label.clone(), "billing", total - total / 2, None, Some((actor,"recorder",0))));
            }
            let mut last_id = None;
            for (name, role, method, amount, medicine, member) in allocations {
                let row = db::query!(tx,r#"INSERT INTO ems_sales
                  (service_type,service_detail,operasi_tingkat,medicine_usage,patient_name,location,qty,price,total,
                   payment_type,medic_name,medic_jabatan,created_at,billing_amount,cash_amount,unit_code)
                  VALUES ({form.service_type},{form.service_detail},{form.operasi_tingkat},{medicine},{form.patient_name},
                   {location},1,{amount},{amount},{method},{name},{role},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                   CASE WHEN {method}='billing' THEN {amount} ELSE 0 END,
                   CASE WHEN {method}='cash' THEN {amount} ELSE 0 END,{unit}) RETURNING id"#).select_one().await?.unwrap();
                let sale_id: i32 = row.try_get("id")?;
                if let Some((user_id, member_role, share)) = member {
                    db::query!(tx,"INSERT INTO ems_service_team_members (sale_id,user_id,member_role,share_amount)
                      VALUES ({sale_id},{user_id},{member_role},{share})").statement().await?;
                }
                last_id = Some(sale_id);
            }
            return Ok(last_id);
        }
        let split_cash = if payment == "cash" { total } else { 0 };
        let split_billing = if payment == "billing" { total } else { 0 };
        let doctor_share = 0;
        let team_share = 0;
        let row = db::query!(tx,r#"INSERT INTO ems_sales
          (service_type,service_detail,operasi_tingkat,medicine_usage,patient_name,location,qty,price,total,
           payment_type,medic_name,medic_jabatan,created_at,billing_amount,cash_amount,doctor_share,team_share,unit_code)
          VALUES ({form.service_type},{form.service_detail},{form.operasi_tingkat},{usage},{form.patient_name},
           {location},{qty},{base},{total},{payment},{user.full_name},{actor_label},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
           {split_billing},{split_cash},{doctor_share},{team_share},{unit}) RETURNING id"#).select_one().await?.unwrap();
        let sale: i32 = row.try_get("id")?;
        db::query!(tx,"INSERT INTO ems_service_team_members (sale_id,user_id,member_role,share_amount)
          VALUES ({sale},{actor},'recorder',{split_cash})").statement().await?;
        Ok(Some(sale))
    }).await?;
    if result.is_none() {
        invalid!(dpjp => "DPJP atau anggota tim tidak valid atau berulang.");
    }
    Ok(Redirect::to("/dashboard/medical-services").with("status", "Layanan medis berhasil disimpan."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<DeleteServices>,
) -> laravel::Result<Redirect> {
    delete_services(&user, form.ids, &form.reason, false).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyDeleteServices {
    #[validate(required, max_items(100))]
    ids: Vec<i32>,
}

pub async fn legacy_destroy(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyDeleteServices>,
) -> laravel::Result<Redirect> {
    delete_services(&user, form.ids, "Penghapusan terpilih melalui rekap EMS legacy.", true).await
}

async fn delete_services(
    user: &UserRh,
    mut ids: Vec<i32>,
    reason: &str,
    source_ids: bool,
) -> laravel::Result<Redirect> {
    ensure_available(user).await?;
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    ids.sort_unstable();
    ids.dedup();
    let count = db::transaction(async |tx| {
        let mut count = 0;
        for requested in ids {
            let id = if source_ids {
                let link = db::query!(tx, "SELECT local_sale_id FROM ems2_medical_service_links WHERE source_id={requested} FOR UPDATE")
                    .select_one().await?;
                match link {
                    Some(row) => match row.try_get::<Option<i32>>("local_sale_id")? {
                        Some(id) => id,
                        None => continue,
                    },
                    None => {
                        let collision = db::query!(tx, "SELECT source_id FROM ems2_medical_service_links WHERE local_sale_id={requested}")
                            .select_one().await?;
                        if collision.is_some() { continue; }
                        requested
                    }
                }
            } else { requested };
            let row = db::query!(tx,r#"SELECT id FROM ems_sales WHERE id={id}
              AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) FOR UPDATE"#).select_one().await?;
            if row.is_none() { continue; }
            db::query!(tx,r#"INSERT INTO ems_service_deletion_audits (sale_id,unit_code,deleted_by,reason,snapshot)
              SELECT id,{unit},{actor},{reason},to_jsonb(s) || jsonb_build_object('team',
                coalesce((SELECT jsonb_agg(to_jsonb(t)) FROM ems_service_team_members t WHERE t.sale_id=s.id),'[]'::jsonb))
              FROM ems_sales s WHERE s.id={id}"#).statement().await?;
            db::query!(tx,"DELETE FROM ems_sales WHERE id={id}").statement().await?;
            count += 1;
        }
        Ok(count)
    }).await?;
    if count == 0 {
        invalid!(ids => "Transaksi tidak ditemukan dalam unit ini.");
    }
    Ok(Redirect::to("/dashboard/medical-services").with("status", "Transaksi terpilih berhasil dihapus dan dicatat."))
}

#[laravel::input]
struct LegacyPriceInput {
    service_type: Option<String>,
    service_detail: Option<String>,
    operasi_tingkat: Option<String>,
    qty: Option<String>,
    is_gunshot: Option<String>,
    #[serde(default)]
    meds: Vec<String>,
}

pub async fn legacy_preview(
    Authenticated(user): Authenticated<UserRh>,
    mut request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    ensure_available(&user).await?;
    request.load_input().await?;
    let input: LegacyPriceInput = request.parse()?;
    let form = StoreService {
        service_type: input.service_type.unwrap_or_default(),
        service_detail: input.service_detail.unwrap_or_default(),
        operasi_tingkat: input.operasi_tingkat.filter(|s| !s.is_empty()),
        qty: Some(
            input
                .qty
                .as_deref()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(1)
                .max(1),
        ),
        is_gunshot: input.is_gunshot.as_deref() == Some("1"),
        meds: input.meds,
        patient_name: None,
        location: None,
        payment_type: None,
        dpjp: None,
        team: Vec::new(),
    };
    let Some(code) = rate_code(&form.service_type, &form.service_detail) else {
        return Ok(Json(
            serde_json::json!({"success":false,"message":"Detail layanan tidak valid."}),
        ));
    };
    let price = match service_price(&form).await {
        Ok(price) => price,
        Err(_) => {
            return Ok(Json(serde_json::json!({
                "success":false, "message":format!("Tarif atau parameter layanan tidak valid: {code}")
            })));
        }
    };
    let treatment = matches!(form.service_type.as_str(), "Pingsan" | "Treatment");
    let medicine_rate = if treatment && form.meds.is_empty() {
        match regulation_price(
            if form.is_gunshot {
                "BLEEDING_PELURU"
            } else {
                "BLEEDING_OBAT"
            },
            None,
        )
        .await
        {
            Ok(rate) => rate,
            Err(_) => {
                return Ok(Json(
                    serde_json::json!({"success":false,"message":"Regulasi obat tidak ditemukan."}),
                ));
            }
        }
    } else {
        price.medicine_rate
    };
    let count = form.meds.len() as i64;
    Ok(Json(serde_json::json!({
        "success": true, "total": price.total,
        "breakdown": {
            "base_price": if form.service_type == "Rawat Inap" { 0 } else { price.base },
            "medicine": {
                "count": count, "per_item": medicine_rate,
                "type": if form.is_gunshot { "PELURU" } else { "NORMAL" },
                "subtotal": i64::from(medicine_rate) * count
            }
        }
    })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyServiceInput {
    #[validate(
        required,
        one_of("Pingsan", "Treatment", "Surat", "Operasi", "Rawat Inap", "Kematian", "Plastik")
    )]
    service_type: String,
    #[validate(max_length(40))]
    service_detail: Option<String>,
    #[validate(one_of("Ringan", "Sedang", "Berat"))]
    operasi_tingkat: Option<String>,
    #[validate(max_length(100))]
    patient_name: Option<String>,
    #[validate(max_length(4))]
    location: Option<String>,
    #[validate(min_value(1), max_value(365))]
    qty: Option<i32>,
    #[validate(one_of("cash", "billing"))]
    payment_type: Option<String>,
    #[serde(default)]
    #[validate(max_items(8))]
    meds: Vec<String>,
    is_gunshot: Option<String>,
    #[validate(max_length(255))]
    dpjp_name: Option<String>,
    #[serde(default)]
    #[validate(max_items(20))]
    team_names: Vec<Option<String>>,
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyServiceInput>,
) -> laravel::Result<Redirect> {
    ensure_available(&user).await?;
    let mut members = Vec::new();
    let mut doctor = None;
    if form.service_type == "Operasi" {
        let names = std::iter::once(form.dpjp_name.as_deref().unwrap_or_default())
            .chain(form.team_names.iter().filter_map(Option::as_deref));
        for (index, name) in names.enumerate() {
            let name = name.trim();
            if name.is_empty() && index > 0 {
                continue;
            }
            let rows = db::query!("SELECT id FROM user_rh WHERE lower(trim(full_name))=lower({name}) AND is_active=1 AND lower(trim(position)) IN ('trainee','training','paramedic','co_asst','(co.ast)','(co. ast)','co.ast','co. ast','co asst','co. asst','co-ass','coasst','general_practitioner','dokter umum','dr umum','general practitioner','gp','specialist','dokter spesialis','dr spesialis','specialist doctor')")
                .select().await?;
            if rows.len() != 1 {
                invalid!(dpjp_name => "Nama DPJP atau tim tidak ditemukan atau tidak unik.");
            }
            let id: i32 = rows[0].try_get("id")?;
            if index == 0 {
                doctor = Some(id);
            } else {
                members.push(id);
            }
        }
    }
    let detail = if form.service_type == "Plastik" {
        "Operasi Plastik".to_owned()
    } else {
        form.service_detail.unwrap_or_default()
    };
    let optional = |value: Option<String>| value.filter(|s| !s.trim().is_empty());
    let input = StoreService {
        service_type: form.service_type,
        service_detail: detail,
        operasi_tingkat: optional(form.operasi_tingkat),
        patient_name: optional(form.patient_name),
        location: optional(form.location),
        qty: form.qty,
        payment_type: optional(form.payment_type),
        meds: form.meds,
        is_gunshot: form.is_gunshot.as_deref() == Some("1"),
        dpjp: doctor,
        team: members,
    };
    save_service(&user, input).await
}
