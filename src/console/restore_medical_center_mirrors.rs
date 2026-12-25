use laravel::console::{Console, command};
use laravel::db;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::actions::medical_center::sync_mirror;

/// Restore missing clinical mirrors from verified EMS2 integration snapshots.
#[command("restore:medical-center-mirrors")]
pub async fn restore_medical_center_mirrors(#[arg(long)] apply: bool, console: &mut Console) -> laravel::Result<()> {
    let rows = db::query!(r#"SELECT s.source_data::text AS data
        FROM ems2_medical_integration_source_snapshots s
        WHERE s.provider='medical_center' AND s.hospital_code='roxwood'
        AND NOT EXISTS (SELECT 1 FROM ems2_medical_center_mirror_links l WHERE l.hospital_code=s.hospital_code AND l.remote_record_id=s.remote_record_id)
        AND NOT EXISTS (SELECT 1 FROM medical_records r WHERE r.source_provider=s.provider
          AND r.source_hospital=s.hospital_code AND r.remote_record_id=s.remote_record_id)"#)
        .select().await?;
    let mut candidates = Vec::new();
    for row in rows {
        let data: Value = serde_json::from_str(&row.try_get::<String>("data")?)
            .map_err(|_| laravel::Error::from(std::io::Error::other("Snapshot tidak valid.")))?;
        let raw = data["record_payload_json"].as_str().unwrap_or_default();
        let hash = Sha256::digest(raw.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let payload: Value = serde_json::from_str(raw)
            .map_err(|_| laravel::Error::from(std::io::Error::other("Payload tidak valid.")))?;
        let id = payload["id"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| payload["id"].to_string());
        let hospital = payload["hospital"].as_str().unwrap_or_default();
        let event = data["remote_event_at"].as_str().map(str::to_owned);
        if data["payload_hash"].as_str() != Some(hash.as_str())
            || data["remote_record_id"].as_str() != Some(id.as_str())
            || !hospital.eq_ignore_ascii_case("roxwood")
            || event.is_none()
        {
            return Err(laravel::Error::from(std::io::Error::other(
                "Identitas snapshot tidak cocok.",
            )));
        }
        candidates.push((
            payload,
            event,
            data["remote_created_at"].as_str().map(str::to_owned),
            data["remote_updated_at"].as_str().map(str::to_owned),
        ));
    }
    let mut restored = 0;
    if apply {
        for (payload, event, created, updated) in &candidates {
            if sync_mirror(
                payload,
                "roxwood",
                event.as_deref(),
                created.as_deref(),
                updated.as_deref(),
                true,
            )
            .await?
            {
                restored += 1;
            }
        }
    }
    console.info(format!(
        "Medical Center mirrors: candidates={} restored={restored}",
        candidates.len()
    ));
    Ok(())
}
