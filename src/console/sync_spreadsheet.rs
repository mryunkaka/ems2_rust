use laravel::console::{Console, command};
use laravel::db;
use laravel::http::client::Client;
use laravel::time::ToSpan;
use sha2::{Digest, Sha256};

struct SpreadsheetSale<'a> {
    buyer: &'a str,
    medic: &'a str,
    position: &'a str,
    package: &'a str,
    price: Option<i32>,
}

fn spreadsheet_sale(record: &csv::StringRecord) -> Option<SpreadsheetSale<'_>> {
    let field = |n| record.get(n).unwrap_or("").trim();
    let (buyer, medic, position, package) = (field(0), field(1), field(2), field(3));
    if buyer.is_empty() || medic.is_empty() || position.is_empty() || package.is_empty() {
        return None;
    }
    let price = field(4).replace(['.', ','], "").parse::<i32>().ok();
    Some(SpreadsheetSale {
        buyer,
        medic,
        position,
        package,
        price,
    })
}

fn transaction_hash(sale: &SpreadsheetSale<'_>, package: &str, price: i32) -> String {
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    Sha256::digest(
        format!(
            "{}|{}|{}|{}|{}",
            normalize(sale.buyer),
            normalize(sale.medic),
            normalize(sale.position),
            normalize(package),
            price
        )
        .as_bytes(),
    )
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect()
}

/// Inspect the configured Google Sheets CSV and optionally import new pharmacy sales.
#[command("sync:pharmacy-spreadsheet")]
pub async fn sync_spreadsheet(
    /// Insert new rows. Without this flag the command only reports counts.
    #[arg(long)]
    apply: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let message = import_spreadsheet(apply).await?;
    console.info(message);
    Ok(())
}

pub(crate) async fn import_spreadsheet(apply: bool) -> laravel::Result<String> {
    let enabled = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='google_sheets'),1)=1 AS enabled")
      .select_one().await?.map(|r|r.try_get::<bool>("enabled")).transpose()?.unwrap_or(false);
    if !enabled {
        return Ok("Google Sheets dinonaktifkan.".to_owned());
    }
    let Some(config) = db::query!("SELECT spreadsheet_id,sheet_gid FROM spreadsheet_settings WHERE id=1")
        .select_one()
        .await?
    else {
        return Ok("Spreadsheet belum dikonfigurasi.".to_owned());
    };
    let id: String = config.try_get("spreadsheet_id")?;
    let gid: String = config.try_get("sheet_gid")?;
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || !gid.chars().all(|c| c.is_ascii_digit())
    {
        return Ok("Konfigurasi spreadsheet tidak valid.".to_owned());
    }
    let url = format!("https://docs.google.com/spreadsheets/d/{id}/export?format=csv&gid={gid}");
    let response = Client::new()
        .timeout(45.seconds())
        .connect_timeout(10.seconds())
        .get(&url)
        .await
        .map_err(|_| laravel::Error::from(std::io::Error::other("Google Sheets tidak dapat dihubungi.")));
    let response = response?;
    let response = response
        .ensure_successful()
        .map_err(|_| laravel::Error::from(std::io::Error::other("Google Sheets menolak permintaan.")))?;
    let body = response.text();
    if body.len() > 10_000_000 || body.trim_start().starts_with('<') {
        return Err(laravel::Error::from(std::io::Error::other(
            "Respons bukan CSV yang valid atau melebihi batas ukuran.",
        )));
    }
    let packages=db::query!("SELECT id,name,price,bandage_qty,ifaks_qty,painkiller_qty FROM packages WHERE coalesce(unit_code,'roxwood')='roxwood' ORDER BY id").select().await?;
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(body.as_bytes());
    let mut imported = 0usize;
    let mut duplicate = 0usize;
    let mut skipped = 0usize;
    for (index, record) in reader.records().enumerate() {
        if index < 2 {
            continue;
        }
        if index >= 900 {
            break;
        }
        let Ok(record) = record else {
            skipped += 1;
            continue;
        };
        let Some(sale) = spreadsheet_sale(&record) else {
            skipped += 1;
            continue;
        };
        let (buyer, medic, position, package) = (sale.buyer, sale.medic, sale.position, sale.package);
        let Some(pkg) = packages.iter().find(|p| {
            p.try_get::<String>("name")
                .is_ok_and(|n| n.eq_ignore_ascii_case(package))
        }) else {
            skipped += 1;
            continue;
        };
        let package: String = pkg.try_get("name")?;
        let price_default: i32 = pkg.try_get("price")?;
        let price = sale.price.unwrap_or(price_default);
        let hash = transaction_hash(&sale, &package, price);
        let exists = db::query!("SELECT id FROM sales WHERE tx_hash={hash}")
            .select_one()
            .await?
            .is_some();
        if exists {
            duplicate += 1;
            continue;
        }
        if apply {
            let pid: i32 = pkg.try_get("id")?;
            let bandage: i32 = pkg.try_get("bandage_qty")?;
            let ifaks: i32 = pkg.try_get("ifaks_qty")?;
            let painkiller: i32 = pkg.try_get("painkiller_qty")?;
            let inserted=db::query!(r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,
              qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
              VALUES ({buyer},{medic},{position},'roxwood',{pid},{package},{price},{bandage},{ifaks},{painkiller},{hash},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
              ON CONFLICT (tx_hash) DO NOTHING RETURNING id"#).select_one().await?;
            if inserted.is_none() {
                duplicate += 1;
                continue;
            }
        }
        imported += 1;
    }
    Ok(format!(
        "Mode: {} | Baru: {imported} | Duplikat: {duplicate} | Dilewati: {skipped}",
        if apply { "apply" } else { "dry-run" }
    ))
}

#[cfg(test)]
mod tests {
    use super::{spreadsheet_sale, transaction_hash};

    #[test]
    fn spreadsheet_rows_require_position_and_package() {
        let record = csv::StringRecord::from(vec!["Buyer", "Medic", "", "Paket A"]);
        assert!(spreadsheet_sale(&record).is_none());
        let record = csv::StringRecord::from(vec!["Buyer", "Medic", "Doctor", ""]);
        assert!(spreadsheet_sale(&record).is_none());
    }

    #[test]
    fn spreadsheet_hash_normalizes_spacing_and_uses_sheet_price() {
        let first = csv::StringRecord::from(vec![" Buyer ", "MEDIC", "Doctor", "Paket A", "2.000"]);
        let second = csv::StringRecord::from(vec!["buyer", "medic", "doctor", "paket a", "2000"]);
        let first = spreadsheet_sale(&first).unwrap();
        let second = spreadsheet_sale(&second).unwrap();
        assert_eq!(first.price, Some(2000));
        assert_eq!(
            transaction_hash(&first, first.package, 2000),
            transaction_hash(&second, second.package, 2000)
        );
        assert_eq!(
            transaction_hash(&first, first.package, 2000),
            "2bf5f936573e916822319d8d2eae74565db3d3ea4f1ddbaad928c00c15e17ed6"
        );
    }
}
