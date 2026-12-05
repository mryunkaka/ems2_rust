use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::authorization::{can_access_pharmacy_recap, can_enter_manual_pharmacy};
use crate::http::handlers::auth;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct DeletePharmacySales {
    #[validate(required, min_items(1), max_items(100), distinct, each(min_value(1)))]
    sale_ids: Vec<i64>,
}

#[derive(laravel::db::FromRow, Serialize)]
struct PharmacyPackage {
    id: i64,
    name: String,
    price: i64,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
}

#[derive(laravel::db::FromRow)]
struct PharmacyProfile {
    tanggal_masuk: Option<String>,
    citizen_id: Option<String>,
    batch: Option<i32>,
}

#[derive(laravel::db::FromRow)]
struct PharmacySalesTotals {
    total_bandage: i64,
    total_ifaks: i64,
    total_painkiller: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePharmacySale {
    #[validate(required, min_length(6), max_length(100))]
    consumer_name: String,
    #[validate(required, min_items(1), max_items(4), distinct, each(min_value(1)))]
    package_ids: Vec<i64>,
    #[validate(required, min_length(64), max_length(64))]
    tx_token: String,
    #[serde(default)]
    custom_package: Option<String>,
    #[serde(default)]
    force_overlimit: Option<String>,
}

pub async fn create_form(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    if !can_access_pharmacy_recap(user.position.as_deref()) || auth::user_is_on_cuti(user.id).await? {
        laravel::abort!(403, "Akses input transaksi ditolak.");
    }

    let unit = effective_unit(&user, &session);
    let user_id = user.id;
    let profile =
        laravel::db::query!("SELECT DATE_FORMAT(tanggal_masuk, '%Y-%m-%d') AS tanggal_masuk, citizen_id, batch FROM user_rh WHERE id = {user_id} LIMIT 1")
            .select_one_as::<PharmacyProfile>()
            .await?;
    let Some(profile) = profile else {
        laravel::abort!(422, "Profil petugas belum lengkap.");
    };
    let packages = if has_column("packages", "unit_code").await? {
        laravel::db::query!(
            "SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages WHERE COALESCE(unit_code, 'roxwood') = {unit} ORDER BY name ASC, id ASC"
        )
        .select_as::<PharmacyPackage>()
        .await?
    } else {
        laravel::db::query!(
            "SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages ORDER BY name ASC, id ASC"
        )
        .select_as::<PharmacyPackage>()
        .await?
    };
    let tx_token = match session
        .get::<String>("pharmacy_tx_token")
        .filter(|token| token.len() == 64)
    {
        Some(token) => token,
        None => {
            let mut random = [0_u8; 32];
            getrandom::fill(&mut random).map_err(|_| laravel::Error::msg("Token transaksi tidak tersedia"))?;
            random.iter().map(|byte| format!("{byte:02x}")).collect::<String>()
        }
    };
    session.put("pharmacy_tx_token", tx_token.clone());

    let manual_entry_allowed = can_enter_manual_pharmacy(user.division.as_deref());
    let manual_tx_token = if manual_entry_allowed {
        let token = match session
            .get::<String>("manual_farmasi_token")
            .filter(|token| token.len() == 64)
        {
            Some(token) => token,
            None => {
                let mut token = [0_u8; 32];
                getrandom::fill(&mut token)
                    .map_err(|_| laravel::Error::msg("Token transaksi manual tidak tersedia"))?;
                token.iter().map(|byte| format!("{byte:02x}")).collect::<String>()
            }
        };
        session.put("manual_farmasi_token", token.clone());
        Some(token)
    } else {
        session.forget("manual_farmasi_token");
        None
    };

    Ok(Json(serde_json::json!({
        "packages": packages,
        "profileComplete": profile.tanggal_masuk.as_deref().is_some_and(|value| !value.trim().is_empty())
            && profile.citizen_id.as_deref().is_some_and(|value| !value.trim().is_empty())
            && profile.batch.is_some_and(|value| value > 0),
        "txToken": tx_token,
        "manualEntryAllowed": manual_entry_allowed,
        "manualTxToken": manual_tx_token,
        "unit": unit,
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    input: ValidRequest<StorePharmacySale>,
) -> laravel::Result<Redirect> {
    if !can_access_pharmacy_recap(user.position.as_deref()) || auth::user_is_on_cuti(user.id).await? {
        laravel::abort!(403, "Akses input transaksi ditolak.");
    }
    let (input, _) = input.into_parts();
    let expected_token = session.get::<String>("pharmacy_tx_token");
    if expected_token.as_deref() != Some(input.tx_token.as_str()) {
        return Ok(
            Redirect::to("/dashboard/rekap_farmasi.php").with("error", "Permintaan tidak valid atau sudah diproses.")
        );
    }
    session.forget("pharmacy_tx_token");

    let user_id = user.id;
    let unit = effective_unit(&user, &session);
    let medic_name = user.full_name;
    let medic_position = user.position.unwrap_or_default();
    let profile =
        laravel::db::query!("SELECT DATE_FORMAT(tanggal_masuk, '%Y-%m-%d') AS tanggal_masuk, citizen_id, batch FROM user_rh WHERE id = {user_id} LIMIT 1")
            .select_one_as::<PharmacyProfile>()
            .await?;
    if !profile.as_ref().is_some_and(|profile| {
        profile
            .tanggal_masuk
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
            && profile
                .citizen_id
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
            && profile.batch.is_some_and(|value| value > 0)
    }) {
        return Ok(Redirect::to("/dashboard/rekap_farmasi.php").with(
            "error",
            "Lengkapi tanggal masuk, Citizen ID, dan batch pada profil sebelum input transaksi.",
        ));
    }

    let consumer_name = normalize_citizen_id(&input.consumer_name);
    if !looks_like_citizen_id(&consumer_name) {
        return Ok(Redirect::to("/dashboard/rekap_farmasi.php").with(
            "error",
            "Citizen ID konsumen tidak valid. Gunakan 6–20 huruf besar/angka dan bukan angka saja.",
        ));
    }
    let blacklist_exists: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'consumer_blacklist'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if blacklist_exists > 0 {
        let blacklist_key = consumer_name.clone();
        let blocked: i64 = laravel::db::query!(
            "SELECT COUNT(*) AS total FROM consumer_blacklist WHERE consumer_name_key = {blacklist_key} AND is_active = 1"
        )
        .scalar()
        .await?
        .unwrap_or_default();
        if blocked > 0 {
            return Ok(Redirect::to("/dashboard/rekap_farmasi.php")
                .with("error", "Citizen ID konsumen ada dalam daftar blacklist."));
        }
    }

    let unit_column = has_column("sales", "unit_code").await?;
    let package_unit_column = has_column("packages", "unit_code").await?;
    let package_ids = input.package_ids;
    let mut packages = Vec::with_capacity(package_ids.len());
    for package_id in &package_ids {
        let package = if package_unit_column {
            laravel::db::query!(
                "SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages WHERE id = {package_id} AND COALESCE(unit_code, 'roxwood') = {unit} LIMIT 1"
            )
            .select_one_as::<PharmacyPackage>()
            .await?
        } else {
            laravel::db::query!(
                "SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages WHERE id = {package_id} LIMIT 1"
            )
            .select_one_as::<PharmacyPackage>()
            .await?
        };
        if let Some(package) = package {
            packages.push(package);
        }
    }
    if packages.len() != package_ids.len() {
        return Ok(Redirect::to("/dashboard/rekap_farmasi.php")
            .with("error", "Paket tidak ditemukan atau bukan milik unit aktif."));
    }

    let custom_package = input.custom_package.as_deref() == Some("1");
    let force_overlimit = input.force_overlimit.as_deref() == Some("1");
    let tx_token = input.tx_token;
    let now_epoch = laravel::now().format("%s").parse::<i64>().unwrap_or_default();
    if let Some(last_tx) = session.get::<i64>("pharmacy_last_tx_ts") {
        let remaining = 10_i64.saturating_sub(now_epoch.saturating_sub(last_tx));
        if remaining > 0 {
            return Ok(Redirect::to("/dashboard/rekap_farmasi.php").with(
                "error",
                format!("Mohon tunggu {remaining} detik sebelum input transaksi berikutnya."),
            ));
        }
    }
    if has_table("farmasi_online_settings").await? {
        let cooldown_minutes: i32 = laravel::db::query!(
            "SELECT COALESCE(cooldown_minutes, 0) FROM farmasi_online_settings ORDER BY id ASC LIMIT 1"
        )
        .scalar()
        .await?
        .unwrap_or_default();
        if cooldown_minutes > 0 {
            let seconds_since_offline: Option<i64> = laravel::db::query!(
                "SELECT TIMESTAMPDIFF(SECOND, session_end, NOW()) FROM user_farmasi_sessions WHERE user_id = {user_id} AND session_end IS NOT NULL ORDER BY session_end DESC LIMIT 1"
            )
            .scalar()
            .await?;
            if let Some(seconds_since_offline) = seconds_since_offline {
                let remaining = i64::from(cooldown_minutes)
                    .saturating_mul(60)
                    .saturating_sub(seconds_since_offline.max(0));
                if remaining > 0 {
                    return Ok(Redirect::to("/dashboard/rekap_farmasi.php").with(
                        "error",
                        format!("Cooldown Medis Online masih aktif. Tunggu {remaining} detik lagi."),
                    ));
                }
            }
        }
    }

    let result = laravel::db::transaction(async |tx| {
            let max_online: Option<i32> = laravel::db::query!(
                tx,
                "SELECT max_online_medics FROM farmasi_online_settings ORDER BY id ASC LIMIT 1 FOR UPDATE"
            )
            .scalar()
            .await?;
            if max_online.unwrap_or_default() > 0 {
                let status: Option<String> = laravel::db::query!(
                    tx,
                    "SELECT status FROM user_farmasi_status WHERE user_id = {user_id} LIMIT 1 FOR UPDATE"
                )
                .scalar()
                .await?;
                if status.as_deref() != Some("online") {
                    let count: i64 = laravel::db::query!(
                        tx,
                        "SELECT COUNT(*) AS total FROM user_farmasi_status WHERE status = 'online'"
                    )
                    .scalar()
                    .await?
                    .unwrap_or_default();
                    if count >= i64::from(max_online.unwrap_or_default()) {
                        return Ok(Err("Maksimal medis online sudah tercapai.".to_owned()));
                    }
                }
            }

            let total_bandage = packages.iter().map(|package| i64::from(package.bandage_qty)).sum::<i64>();
            let total_ifaks = packages.iter().map(|package| i64::from(package.ifaks_qty)).sum::<i64>();
            let total_painkiller = packages.iter().map(|package| i64::from(package.painkiller_qty)).sum::<i64>();
            let totals = if unit_column {
                laravel::db::query!(
                    tx,
                    "SELECT COALESCE(SUM(qty_bandage),0) AS total_bandage, COALESCE(SUM(qty_ifaks),0) AS total_ifaks, COALESCE(SUM(qty_painkiller),0) AS total_painkiller FROM sales WHERE DATE(created_at) = CURDATE() AND unit_code = {unit} AND UPPER(REPLACE(REPLACE(REPLACE(REPLACE(TRIM(consumer_name), ' ', ''), '-', ''), '.', ''), '/', '')) = {consumer_name}"
                )
                .select_one_as::<PharmacySalesTotals>()
                .await?
                .unwrap_or(PharmacySalesTotals { total_bandage: 0, total_ifaks: 0, total_painkiller: 0 })
            } else {
                laravel::db::query!(
                    tx,
                    "SELECT COALESCE(SUM(qty_bandage),0) AS total_bandage, COALESCE(SUM(qty_ifaks),0) AS total_ifaks, COALESCE(SUM(qty_painkiller),0) AS total_painkiller FROM sales WHERE DATE(created_at) = CURDATE() AND UPPER(REPLACE(REPLACE(REPLACE(REPLACE(TRIM(consumer_name), ' ', ''), '-', ''), '.', ''), '/', '')) = {consumer_name}"
                )
                .select_one_as::<PharmacySalesTotals>()
                .await?
                .unwrap_or(PharmacySalesTotals { total_bandage: 0, total_ifaks: 0, total_painkiller: 0 })
            };
            if totals.total_bandage + totals.total_ifaks + totals.total_painkiller > 0 {
                return Ok(Err("Satu Citizen ID hanya boleh memiliki satu transaksi farmasi per hari.".to_owned()));
            }
            let exceeds_limit = totals.total_bandage + total_bandage > 30
                || totals.total_ifaks + total_ifaks > 10
                || totals.total_painkiller + total_painkiller > 10;
            if exceeds_limit && !force_overlimit {
                return Ok(Err("Transaksi melebihi batas harian. Konfirmasi opsi pengecualian untuk melanjutkan.".to_owned()));
            }

            if custom_package {
                let package_id = packages.first().map(|package| package.id).unwrap_or_default();
                let package_name = "Paket Custom".to_owned();
                let price = packages.iter().map(|package| package.price).sum::<i64>();
                let hash = format!("{}|custom", tx_token);
                let tx_hash = hash_sha256(&hash);
                if unit_column {
                    laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, created_at, tx_hash) VALUES ({consumer_name}, {medic_name}, {user_id}, {medic_position}, {unit}, {package_id}, {package_name}, {price}, {total_bandage}, {total_ifaks}, {total_painkiller}, NOW(), {tx_hash})").insert().await?;
                } else {
                    laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, created_at, tx_hash) VALUES ({consumer_name}, {medic_name}, {user_id}, {medic_position}, {package_id}, {package_name}, {price}, {total_bandage}, {total_ifaks}, {total_painkiller}, NOW(), {tx_hash})").insert().await?;
                }
            } else {
                for package in &packages {
                    let package_id = package.id;
                    let package_name = package.name.as_str();
                    let price = package.price;
                    let bandage_qty = package.bandage_qty;
                    let ifaks_qty = package.ifaks_qty;
                    let painkiller_qty = package.painkiller_qty;
                    let hash = format!("{}|{}", tx_token, package_id);
                    let tx_hash = hash_sha256(&hash);
                    if unit_column {
                        laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, created_at, tx_hash) VALUES ({consumer_name}, {medic_name}, {user_id}, {medic_position}, {unit}, {package_id}, {package_name}, {price}, {bandage_qty}, {ifaks_qty}, {painkiller_qty}, NOW(), {tx_hash})").insert().await?;
                    } else {
                        laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, created_at, tx_hash) VALUES ({consumer_name}, {medic_name}, {user_id}, {medic_position}, {package_id}, {package_name}, {price}, {bandage_qty}, {ifaks_qty}, {painkiller_qty}, NOW(), {tx_hash})").insert().await?;
                    }
                }
            }

            laravel::db::query!(
                tx,
                "INSERT INTO user_farmasi_status (user_id, status, last_activity_at, last_confirm_at, auto_offline_at) VALUES ({user_id}, 'online', NOW(), NOW(), NULL) ON DUPLICATE KEY UPDATE status = 'online', last_activity_at = NOW(), last_confirm_at = NOW(), auto_offline_at = NULL, updated_at = NOW()"
            )
            .insert()
            .await?;
            let active_session: Option<i64> = laravel::db::query!(
                tx,
                "SELECT id FROM user_farmasi_sessions WHERE user_id = {user_id} AND session_end IS NULL LIMIT 1"
            )
            .scalar()
            .await?;
            if active_session.is_none() {
                laravel::db::query!(
                    tx,
                    "INSERT INTO user_farmasi_sessions (user_id, medic_name, medic_jabatan, session_start) VALUES ({user_id}, {medic_name}, {medic_position}, NOW())"
                )
                .insert()
                .await?;
            }
            Ok(Ok(()))
        })
        .await?;

    let () = match result {
        Ok(()) => (),
        Err(message) => {
            return Ok(Redirect::to("/dashboard/rekap_farmasi.php").with("error", message));
        }
    };

    session.put("pharmacy_last_tx_ts", now_epoch);
    let activity_description = format!("Transaksi farmasi tersimpan ({})", packages.len());
    let _ = laravel::db::query!(
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ('transaction', {user_id}, {medic_name}, {activity_description})"
    )
    .insert()
    .await;
    Ok(Redirect::to("/dashboard/rekap_farmasi.php").with(
        "status",
        format!(
            "Transaksi {consumer_name} berhasil disimpan ({} paket).",
            packages.len()
        ),
    ))
}

async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn has_table(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| auth::normalize_unit(&unit))
            .unwrap_or_else(|| auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
    } else {
        auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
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

fn hash_sha256(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    session: Session,
    input: ValidRequest<DeletePharmacySales>,
) -> laravel::Result<Redirect> {
    if !can_access_pharmacy_recap(user.position.as_deref()) || auth::user_is_on_cuti(user.id).await? {
        laravel::abort!(403, "Akses penghapusan transaksi ditolak.");
    }

    let (input, _) = input.into_parts();
    let unit = if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|value| auth::normalize_unit(&value))
            .unwrap_or_else(|| auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
    } else {
        auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    };
    let medic_name = user.full_name;
    let has_unit_column: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'sales' AND COLUMN_NAME = 'unit_code'"
    )
    .scalar()
    .await?
    .unwrap_or_default();

    let ids = input.sale_ids;
    let owner_filter = col("medic_name").eq(medic_name.as_str());
    let unit_filter = col("unit_code").eq(unit);
    let deleted = if has_unit_column > 0 {
        db::table("sales")
            .filter(col("id").is_in(&ids) & owner_filter & unit_filter)
            .delete()
            .await?
    } else {
        db::table("sales")
            .filter(col("id").is_in(&ids) & owner_filter)
            .delete()
            .await?
    };

    if deleted == 0 {
        return Ok(Redirect::to("/dashboard/rekap_farmasi.php")
            .with("error", "Tidak ada transaksi milik Anda yang dapat dihapus."));
    }

    let user_id = user.id;
    let description = format!("Menghapus {deleted} transaksi");
    let _ = laravel::db::query!(
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ('delete', {user_id}, {medic_name}, {description})"
    )
    .insert()
    .await;

    Ok(Redirect::to("/dashboard/rekap_farmasi.php").with("status", format!("{deleted} transaksi berhasil dihapus.")))
}
