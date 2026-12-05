use laravel::prelude::*;
use serde::Serialize;
use time::{Duration, OffsetDateTime};

use crate::http::handlers::auth;
use crate::models::User;

#[laravel::query]
pub struct CooperationMemberQuery {
    citizen_id: Option<String>,
    unit: Option<String>,
}

#[laravel::input]
pub struct CooperationMemberRequest {
    citizen_id: Option<String>,
    unit: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct MemberRow {
    cooperation_id: i64,
    institution_name: String,
    period_type: String,
    notes: Option<String>,
    unit_code: String,
    member_id: i64,
    member_name: Option<String>,
    citizen_id: String,
}

#[derive(laravel::db::FromRow)]
struct PackageRow {
    id: i64,
    name: String,
    price: i64,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CooperationMemberQuery>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    show_status(user, query.citizen_id, query.unit, session).await
}

pub async fn show_post(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let input: CooperationMemberRequest = request.parse()?;
    show_status(user, input.citizen_id, input.unit, session).await
}

async fn show_status(
    user: User,
    citizen_id_input: Option<String>,
    requested_unit: Option<String>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    let citizen_id = normalize_citizen_id(citizen_id_input.as_deref().unwrap_or_default());
    if !looks_like_citizen_id(&citizen_id) {
        return Ok(Json(serde_json::json!({
            "success": true,
            "is_cooperation_member": false,
            "member": null,
        })));
    }

    let unit = effective_unit(&user, &session, requested_unit.as_deref());
    if !tables_ready().await? {
        return Ok(Json(serde_json::json!({
            "success": true,
            "is_cooperation_member": false,
            "member": null,
        })));
    }
    let Some(member) = laravel::db::query!(
        "SELECT gc.id AS cooperation_id, gc.institution_name, gc.period_type, gc.notes, gc.unit_code, gcm.id AS member_id, gcm.member_name, gcm.citizen_id FROM general_affair_cooperations gc INNER JOIN general_affair_cooperation_members gcm ON gcm.cooperation_id = gc.id AND gcm.is_active = 1 WHERE gc.is_active = 1 AND gc.unit_code = {unit} AND gcm.citizen_id = {citizen_id} ORDER BY gc.id DESC, gcm.id DESC LIMIT 1"
    )
    .select_one_as::<MemberRow>()
    .await?
    else {
        return Ok(Json(serde_json::json!({
            "success": true,
            "is_cooperation_member": false,
            "member": null,
        })));
    };

    let mut notes = parse_notes(member.notes.as_deref().unwrap_or_default());
    let period = period_meta(&member.period_type);
    let sales_ready = sales_columns_ready().await?;
    let package_rows = laravel::db::query!(
        "SELECT p.id, p.name, p.price, p.bandage_qty, p.ifaks_qty, p.painkiller_qty FROM general_affair_cooperation_packages gcp INNER JOIN packages p ON p.id = gcp.package_id WHERE gcp.cooperation_id = {member.cooperation_id} AND COALESCE(p.unit_code, 'roxwood') = {unit} ORDER BY p.name ASC"
    )
    .select_as::<PackageRow>()
    .await?;
    if notes.medicine_qtys["bandage_qty"] == 0
        && notes.medicine_qtys["ifaks_qty"] == 0
        && notes.medicine_qtys["painkiller_qty"] == 0
    {
        notes.medicine_qtys = serde_json::json!({
            "bandage_qty": package_rows.iter().map(|package| i64::from(package.bandage_qty.max(0))).sum::<i64>(),
            "ifaks_qty": package_rows.iter().map(|package| i64::from(package.ifaks_qty.max(0))).sum::<i64>(),
            "painkiller_qty": package_rows.iter().map(|package| i64::from(package.painkiller_qty.max(0))).sum::<i64>(),
        });
    }

    let mut packages = Vec::with_capacity(package_rows.len());
    let mut eligible_ids = Vec::with_capacity(package_rows.len());
    let mut used_ids = Vec::new();
    for package in package_rows {
        let usage = if sales_ready {
            if notes.claim_scope == "per_institution" {
                laravel::db::query!("SELECT COALESCE(DATE_FORMAT(MAX(created_at), '%Y-%m-%d %H:%i:%s'), '') FROM sales WHERE cooperation_id = {member.cooperation_id} AND package_id = {package.id} AND cooperation_claimed_free = 1 AND cooperation_period_key = {period.key}")
                    .scalar::<String>().await?.unwrap_or_default()
            } else {
                laravel::db::query!("SELECT COALESCE(DATE_FORMAT(MAX(created_at), '%Y-%m-%d %H:%i:%s'), '') FROM sales WHERE cooperation_member_id = {member.member_id} AND package_id = {package.id} AND cooperation_claimed_free = 1 AND cooperation_period_key = {period.key}")
                    .scalar::<String>().await?.unwrap_or_default()
            }
        } else {
            String::new()
        };
        let claimed = !usage.is_empty();
        eligible_ids.push(package.id);
        if claimed {
            used_ids.push(package.id);
        }
        packages.push(serde_json::json!({
            "id": package.id,
            "name": package.name,
            "price": package.price,
            "bandage_qty": package.bandage_qty,
            "ifaks_qty": package.ifaks_qty,
            "painkiller_qty": package.painkiller_qty,
            "claimed_in_period": claimed,
            "last_claim_at": usage,
        }));
    }

    let member_json = serde_json::json!({
        "cooperation_id": member.cooperation_id,
        "member_id": member.member_id,
        "institution_name": member.institution_name,
        "period_type": member.period_type,
        "period_label": period.label,
        "period_meta": period,
        "notes": notes.notes,
        "claim_scope": notes.claim_scope,
        "claim_scope_label": if notes.claim_scope == "per_institution" { "Per Instansi" } else { "Per Orang" },
        "member_name": member.member_name.unwrap_or_default(),
        "citizen_id": member.citizen_id,
        "unit_code": member.unit_code,
        "medicine_qtys": notes.medicine_qtys,
        "eligible_package_ids": eligible_ids,
        "used_package_ids": used_ids,
        "packages": packages,
    });
    Ok(Json(serde_json::json!({
        "success": true,
        "is_cooperation_member": true,
        "member": member_json,
    })))
}

#[derive(Serialize)]
struct PeriodMeta {
    #[serde(rename = "type")]
    kind: String,
    key: String,
    label: String,
    start: String,
    end: String,
}

fn period_meta(period_type: &str) -> PeriodMeta {
    let now = OffsetDateTime::now_utc() + Duration::hours(7);
    let date = now.date();
    let (start, end, key, label) = match period_type {
        "weekly" => {
            let monday = date - Duration::days(i64::from(date.weekday().number_days_from_monday()));
            let sunday = monday + Duration::days(6);
            let week = monday.iso_week();
            let iso_year = if monday.month() == time::Month::December && week == 1 {
                monday.year() + 1
            } else if monday.month() == time::Month::January && week >= 52 {
                monday.year() - 1
            } else {
                monday.year()
            };
            (
                monday,
                sunday,
                format!("{iso_year}-W{week:02}"),
                format!(
                    "{} {} {} - {} {} {}",
                    monday.day(),
                    month_short(monday.month()),
                    monday.year(),
                    sunday.day(),
                    month_short(sunday.month()),
                    sunday.year()
                ),
            )
        }
        "monthly" => {
            let first = date.replace_day(1).unwrap_or(date);
            let next_month = if first.month() == time::Month::December {
                first
                    .replace_year(first.year() + 1)
                    .unwrap_or(first)
                    .replace_month(time::Month::January)
                    .unwrap_or(first)
            } else {
                first
                    .replace_month(time::Month::try_from(u8::from(first.month()) + 1).unwrap_or(first.month()))
                    .unwrap_or(first)
            };
            let last = next_month - Duration::days(1);
            (
                first,
                last,
                format!("{}-{:02}", first.year(), u8::from(first.month())),
                format!("{} {}", month_name(first.month()), first.year()),
            )
        }
        _ => (
            date,
            date,
            date.to_string(),
            format!("{} {} {}", date.day(), month_short(date.month()), date.year()),
        ),
    };
    PeriodMeta {
        kind: period_type.to_owned(),
        key,
        label,
        start: format!("{start} 00:00:00"),
        end: format!("{end} 23:59:59"),
    }
}

fn month_short(month: time::Month) -> &'static str {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][usize::from(u8::from(month) - 1)]
}

fn month_name(month: time::Month) -> &'static str {
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ][usize::from(u8::from(month) - 1)]
}

struct ParsedNotes {
    claim_scope: String,
    notes: String,
    medicine_qtys: serde_json::Value,
}

fn parse_notes(raw: &str) -> ParsedNotes {
    let mut claim_scope = "per_person".to_owned();
    let mut medicine = [0_i64; 3];
    let mut clean = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let normalized = trimmed.to_ascii_lowercase();
        if let Some(value) = normalized
            .strip_prefix("[claim_scope:")
            .and_then(|s| s.strip_suffix(']'))
            && (value == "per_person" || value == "per_institution")
        {
            claim_scope = value.to_owned();
            continue;
        }
        if normalized == "[calculation_mode:manual]" || normalized == "[calculation_mode:per_member_auto]" {
            continue;
        }
        let fields = ["bandage_qty", "ifaks_qty", "painkiller_qty"];
        let mut matched = false;
        for (index, field) in fields.iter().enumerate() {
            if let Some(value) = normalized
                .strip_prefix(&format!("[{field}:"))
                .and_then(|s| s.strip_suffix(']'))
                && !value.is_empty()
                && value.chars().all(|character| character.is_ascii_digit())
            {
                let value = value.parse::<i64>().unwrap_or(i64::MAX);
                medicine[index] = value.max(0);
                matched = true;
            }
        }
        if !matched {
            clean.push(line);
        }
    }
    ParsedNotes {
        claim_scope,
        notes: clean.join("\n").trim().to_owned(),
        medicine_qtys: serde_json::json!({
            "bandage_qty": medicine[0],
            "ifaks_qty": medicine[1],
            "painkiller_qty": medicine[2],
        }),
    }
}

async fn tables_ready() -> laravel::Result<bool> {
    let count = laravel::db::query!("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name IN ('general_affair_cooperations', 'general_affair_cooperation_members', 'general_affair_cooperation_packages', 'packages')")
        .scalar::<i64>().await?.unwrap_or_default();
    Ok(count == 4)
}

async fn sales_columns_ready() -> laravel::Result<bool> {
    let count = laravel::db::query!("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'sales' AND column_name IN ('original_price', 'cooperation_discount_amount', 'cooperation_id', 'cooperation_member_id', 'cooperation_period_type', 'cooperation_period_key', 'cooperation_claimed_free')")
        .scalar::<i64>().await?.unwrap_or_default();
    Ok(count == 7)
}

fn effective_unit(user: &User, session: &Session, requested_unit: Option<&str>) -> &'static str {
    let user_unit = auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    if !user.can_view_all_units.unwrap_or(false) {
        return user_unit;
    }

    if let Some(requested) = requested_unit
        .filter(|unit| !unit.trim().is_empty())
        .map(auth::normalize_unit)
        .filter(|unit| matches!(*unit, "alta" | "roxwood"))
    {
        session.put("ems_active_unit", requested);
        return requested;
    }

    session
        .get::<String>("ems_active_unit")
        .map(|unit| auth::normalize_unit(&unit))
        .filter(|unit| matches!(*unit, "alta" | "roxwood"))
        .unwrap_or(user_unit)
}

fn normalize_citizen_id(value: &str) -> String {
    value
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn looks_like_citizen_id(value: &str) -> bool {
    (6..=20).contains(&value.len())
        && !value.chars().all(|character| character.is_ascii_digit())
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() && !character.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::{looks_like_citizen_id, normalize_citizen_id, parse_notes, period_meta};

    #[test]
    fn normalizes_and_validates_member_identifiers_like_legacy() {
        let normalized = normalize_citizen_id("  ab-123 456 ");
        assert_eq!(normalized, "AB123456");
        assert!(looks_like_citizen_id(&normalized));
        assert!(!looks_like_citizen_id("12345678"));
        assert!(!looks_like_citizen_id("ABC12"));
    }

    #[test]
    fn parses_claim_and_medicine_metadata_without_exposing_internal_tags() {
        let parsed =
            parse_notes("[CLAIM_SCOPE:PER_INSTITUTION]\n[CALCULATION_MODE:MANUAL]\n[BANDAGE_QTY:4]\nKhusus anggota");
        assert_eq!(parsed.claim_scope, "per_institution");
        assert_eq!(parsed.notes, "Khusus anggota");
        assert_eq!(parsed.medicine_qtys["bandage_qty"], 4);
    }

    #[test]
    fn creates_daily_weekly_and_monthly_claim_keys() {
        assert!(period_meta("daily").key.len() == 10);
        assert!(period_meta("weekly").key.contains("-W"));
        assert!(period_meta("monthly").key.len() == 7);
    }
}
