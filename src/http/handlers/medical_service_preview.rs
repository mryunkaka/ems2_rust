use laravel::prelude::*;
use serde::Serialize;

use crate::models::User;

#[laravel::input]
struct PreviewInput {
    service_type: Option<String>,
    service_detail: Option<String>,
    operasi_tingkat: Option<String>,
    qty: Option<i64>,
    is_gunshot: Option<String>,
    meds: Option<Vec<String>>,
}

#[derive(laravel::db::FromRow)]
struct Regulation {
    price_type: String,
    price_min: i64,
    price_max: i64,
}

#[derive(Serialize)]
struct PreviewResponse {
    success: bool,
    total: i64,
    breakdown: PriceBreakdown,
}

#[derive(Serialize)]
struct PriceBreakdown {
    base_price: i64,
    medicine: MedicineBreakdown,
}

#[derive(Serialize)]
struct MedicineBreakdown {
    count: usize,
    per_item: i64,
    #[serde(rename = "type")]
    medicine_type: &'static str,
    subtotal: i64,
}

pub async fn preview(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    if user.id <= 0 {
        return error_response("Unauthorized", 401);
    }
    let input: PreviewInput = match request.parse() {
        Ok(input) => input,
        Err(_) => return error_response("Data perhitungan tidak valid", 422),
    };

    match calculate(input).await {
        Ok(result) => Json(result)
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0"),
        Err((message, status)) => error_response(message, status),
    }
}

async fn calculate(input: PreviewInput) -> Result<PreviewResponse, (&'static str, u16)> {
    let gunshot = input.is_gunshot.as_deref() == Some("1");
    let medicine_count = input.meds.as_ref().map_or(0, Vec::len);
    let service_type = input.service_type.as_deref().unwrap_or_default();
    let service_detail = input.service_detail.as_deref().unwrap_or_default();
    let mut base_price = 0_i64;
    let mut medicine_price = 0_i64;

    let total = match service_type {
        "Pingsan" => {
            let code = match service_detail {
                "RS" => "PP_RS",
                "Paleto" => "PP_PALETO",
                "Gunung/Laut" => "PP_GUNUNG",
                "Zona Perang" => "PP_PERANG",
                "UFC" => "PP_UFC",
                _ => return Err(("Regulasi tidak ditemukan", 422)),
            };
            base_price = regulation_price(code).await?;
            medicine_price = regulation_price(if gunshot { "BLEEDING_PELURU" } else { "BLEEDING_OBAT" }).await?;
            base_price
                .checked_add(
                    medicine_price
                        .checked_mul(medicine_count as i64)
                        .ok_or(("Harga di luar batas", 422))?,
                )
                .ok_or(("Harga di luar batas", 422))?
        }
        "Treatment" => {
            base_price = regulation_price(if service_detail == "RS" { "TR_RS" } else { "TR_LUAR" }).await?;
            medicine_price = regulation_price(if gunshot { "BLEEDING_PELURU" } else { "BLEEDING_OBAT" }).await?;
            base_price
                .checked_add(
                    medicine_price
                        .checked_mul(medicine_count as i64)
                        .ok_or(("Harga di luar batas", 422))?,
                )
                .ok_or(("Harga di luar batas", 422))?
        }
        "Surat" => {
            base_price = regulation_price(if service_detail == "Kesehatan" {
                "SK_KES"
            } else {
                "SK_PSI"
            })
            .await?;
            base_price
        }
        "Operasi" => {
            let level = input
                .operasi_tingkat
                .as_deref()
                .filter(|value| !value.is_empty())
                .ok_or(("Tingkat operasi wajib dipilih", 422))?;
            let code = if service_detail == "Besar" {
                "OP_BESAR"
            } else {
                "OP_KECIL"
            };
            let regulation = find_regulation(code).await?;
            let Some(regulation) = regulation else {
                return Err(("Regulasi operasi tidak ditemukan", 422));
            };
            base_price = operation_price(&regulation, level)?;
            base_price
        }
        "Rawat Inap" => {
            let per_day = regulation_price(if service_detail == "Reguler" {
                "RI_REG"
            } else {
                "RI_VIP"
            })
            .await?;
            per_day
                .checked_mul(input.qty.unwrap_or(1).max(1))
                .ok_or(("Harga di luar batas", 422))?
        }
        "Kematian" => {
            base_price = regulation_price(if service_detail == "Pemakaman" {
                "PEMAKAMAN"
            } else {
                "KREMASI"
            })
            .await?;
            base_price
        }
        _ => 0,
    };

    let medicine_subtotal = medicine_price
        .checked_mul(medicine_count as i64)
        .ok_or(("Harga di luar batas", 422))?;
    Ok(PreviewResponse {
        success: true,
        total,
        breakdown: PriceBreakdown {
            base_price,
            medicine: MedicineBreakdown {
                count: medicine_count,
                per_item: medicine_price,
                medicine_type: if gunshot { "PELURU" } else { "NORMAL" },
                subtotal: medicine_subtotal,
            },
        },
    })
}

async fn regulation_price(code: &str) -> Result<i64, (&'static str, u16)> {
    let regulation = find_regulation(code).await?;
    let Some(regulation) = regulation else {
        return Err(("Regulasi tidak ditemukan", 422));
    };
    if regulation.price_type == "RANGE" {
        return random_inclusive(regulation.price_min, regulation.price_max)
            .ok_or(("Rentang harga regulasi tidak valid", 422));
    }
    Ok(regulation.price_min)
}

async fn find_regulation(code: &str) -> Result<Option<Regulation>, (&'static str, u16)> {
    laravel::db::query!(
        "SELECT price_type, price_min, price_max FROM medical_regulations WHERE code = {code} AND is_active = 1 LIMIT 1"
    )
    .select_one_as::<Regulation>()
    .await
    .map_err(|error| {
        tracing::error!(error = %error, "Medical service price lookup failed; details redacted");
        ("Harga layanan sementara tidak tersedia", 503)
    })
}

fn operation_price(regulation: &Regulation, level: &str) -> Result<i64, (&'static str, u16)> {
    let min = regulation.price_min;
    let max = regulation.price_max;
    let difference = max
        .checked_sub(min)
        .filter(|value| *value >= 0)
        .ok_or(("Rentang harga regulasi tidak valid", 422))?;
    let step = difference / 3;
    let (low, high) = match level {
        "Ringan" => (min, min.checked_add(step).ok_or(("Harga di luar batas", 422))?),
        "Sedang" => (
            min.checked_add(step)
                .and_then(|value| value.checked_add(1))
                .ok_or(("Harga di luar batas", 422))?,
            min.checked_add(step.checked_mul(2).ok_or(("Harga di luar batas", 422))?)
                .ok_or(("Harga di luar batas", 422))?,
        ),
        "Berat" => (
            min.checked_add(step.checked_mul(2).ok_or(("Harga di luar batas", 422))?)
                .and_then(|value| value.checked_add(1))
                .ok_or(("Harga di luar batas", 422))?,
            max,
        ),
        _ => return Err(("Tingkat operasi tidak valid", 422)),
    };
    random_inclusive(low, high).ok_or(("Rentang harga regulasi tidak valid", 422))
}

fn random_inclusive(min: i64, max: i64) -> Option<i64> {
    if max < min {
        return None;
    }
    let width: u64 = (max as i128 - min as i128 + 1).try_into().ok()?;
    let threshold = width.wrapping_neg() % width;
    loop {
        let mut bytes = [0_u8; 8];
        getrandom::fill(&mut bytes).ok()?;
        let sample = u64::from_ne_bytes(bytes);
        if sample >= threshold {
            return (min as i128 + (sample % width) as i128).try_into().ok();
        }
    }
}

fn error_response(message: &str, status: u16) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(status)
        .with_header("cache-control", "private, no-store, max-age=0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_bands_match_legacy_thirds() {
        let regulation = Regulation {
            price_type: "RANGE".into(),
            price_min: 10,
            price_max: 40,
        };
        let light = operation_price(&regulation, "Ringan").unwrap();
        let medium = operation_price(&regulation, "Sedang").unwrap();
        let severe = operation_price(&regulation, "Berat").unwrap();
        assert!((10..=20).contains(&light));
        assert!((21..=30).contains(&medium));
        assert!((31..=40).contains(&severe));
        assert_eq!(
            operation_price(&regulation, "invalid").unwrap_err().0,
            "Tingkat operasi tidak valid"
        );
    }

    #[test]
    fn inclusive_random_range_handles_single_value_and_invalid_bounds() {
        for _ in 0..10 {
            assert_eq!(random_inclusive(7, 7), Some(7));
        }
        assert_eq!(random_inclusive(2, 1), None);
    }
}
