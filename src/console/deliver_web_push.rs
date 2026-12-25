use laravel::console::{Console, command};
use laravel::db;
use laravel_webpush::{ClientConfig, Options, Subscription, Vapid, VapidKeys, WebPushClient};
use std::time::Duration;

use crate::http::handlers::web_push;

fn notification_content(kind: &str) -> (&'static str, &'static str, &'static str) {
    match kind {
        "operasi" => (
            "Permohonan Operasi Plastik",
            "Ada permohonan yang menunggu persetujuan Anda.",
            "/dashboard/plastic-surgeries",
        ),
        "medical_record" => (
            "Kontak Masuk Rekam Medis",
            "Ada rekam medis masuk yang perlu Anda cek.",
            "/dashboard/medical-records",
        ),
        "medical_record_validation" => (
            "Validasi Rekam Medis",
            "Ada data rekam medis yang perlu Anda periksa.",
            "/dashboard/medical-records",
        ),
        "leave_request" => (
            "Status Pengajuan",
            "Ada pembaruan pengajuan cuti atau resign Anda.",
            "/dashboard/leave-requests",
        ),
        "dispatcher" => (
            "Tugas Dispatcher",
            "Ada pembaruan tugas dispatcher Anda.",
            "/dashboard/dispatcher",
        ),
        "disciplinary_reduction_request" => (
            "Validasi Pengurangan Poin",
            "Ada pembaruan pengurangan poin yang perlu Anda cek.",
            "/dashboard/reduction-requests",
        ),
        "announcement" => (
            "Pengumuman EMS",
            "Ada pengumuman baru. Buka dashboard untuk melihat detail.",
            "/dashboard",
        ),
        "pharmacy_force_offline" | "pharmacy_auto_offline" => (
            "Status Farmasi",
            "Status jaga farmasi Anda berubah. Buka dashboard untuk memeriksa.",
            "/dashboard/pharmacy-summary",
        ),
        "pharmacy_idle_warning" => (
            "Konfirmasi Status Farmasi",
            "Status farmasi Anda akan otomatis offline. Buka dashboard untuk mengonfirmasi.",
            "/dashboard/pharmacy-summary",
        ),
        "pharmacy_blacklist_rejected"
        | "pharmacy_mdt_rejected"
        | "pharmacy_transaction_updated"
        | "pharmacy_transaction_deleted"
        | "pharmacy_transaction_bulk_deleted" => (
            "Audit Farmasi",
            "Ada pembaruan transaksi farmasi yang perlu Anda periksa.",
            "/dashboard/pharmacy-summary",
        ),
        _ => (
            "EMS Roxwood",
            "Ada notifikasi baru. Buka dashboard untuk melihat detail.",
            "/dashboard",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::notification_content;

    #[test]
    fn notification_content_links_to_the_relevant_dashboard() {
        for (kind, path) in [
            ("operasi", "/dashboard/plastic-surgeries"),
            ("medical_record_validation", "/dashboard/medical-records"),
            ("leave_request", "/dashboard/leave-requests"),
            ("dispatcher", "/dashboard/dispatcher"),
            ("disciplinary_reduction_request", "/dashboard/reduction-requests"),
            ("pharmacy_mdt_rejected", "/dashboard/pharmacy-summary"),
            ("pharmacy_transaction_deleted", "/dashboard/pharmacy-summary"),
            ("unknown", "/dashboard"),
        ] {
            assert_eq!(notification_content(kind).2, path);
        }
    }
}

#[command("push:deliver")]
pub async fn deliver_web_push(console: &mut Console) -> laravel::Result<()> {
    let Some(public) = web_push::public_key() else {
        console.info("Web Push belum dikonfigurasi.");
        return Ok(());
    };
    let private = std::env::var("WEB_PUSH_PRIVATE_KEY").unwrap_or_default();
    let subject = std::env::var("WEB_PUSH_SUBJECT").unwrap_or_else(|_| "https://roxwoodhospitalime.my.id".into());
    let Ok(keys) = VapidKeys::from_base64(&public, &private) else {
        return Ok(());
    };
    let Ok(vapid) = Vapid::new(keys, subject) else {
        return Ok(());
    };
    let config = ClientConfig::new(vapid).timeouts(Duration::from_secs(15), Duration::from_secs(5));
    let Ok(client) = WebPushClient::new(config) else {
        return Ok(());
    };
    let mut delivered = 0;
    for _ in 0..20 {
        let Some(row) = db::query!(
            "UPDATE web_push_outbox SET lease_until=CURRENT_TIMESTAMP+INTERVAL '60 seconds',attempts=attempts+1
             WHERE id=(SELECT id FROM web_push_outbox
               WHERE delivered_at IS NULL AND failed_at IS NULL AND available_at<=CURRENT_TIMESTAMP
               AND (lease_until IS NULL OR lease_until<CURRENT_TIMESTAMP)
               ORDER BY id FOR UPDATE SKIP LOCKED LIMIT 1)
             RETURNING id,subscription_id,attempts"
        )
        .select_one()
        .await?
        else {
            break;
        };
        let id: i64 = row.try_get("id")?;
        let subscription_id: i32 = row.try_get("subscription_id")?;
        let attempts: i32 = row.try_get("attempts")?;
        let sub = db::query!(
            "SELECT s.endpoint,s.p256dh,s.auth,
             CASE WHEN n.id IS NOT NULL THEN 'pharmacy_idle_warning' ELSE COALESCE(i.type,'') END AS notification_type FROM user_push_subscriptions s
             JOIN web_push_outbox o ON o.subscription_id=s.id
             LEFT JOIN user_inbox i ON i.id=o.inbox_id AND i.user_id=s.user_id
             LEFT JOIN user_farmasi_notifications n ON n.id=o.pharmacy_notification_id AND n.user_id=s.user_id AND n.is_read=0
             LEFT JOIN user_farmasi_status p ON p.user_id=n.user_id AND p.status='online'
             WHERE o.id={id} AND s.app_origin='ems2-rust' AND (i.id IS NOT NULL OR (n.id IS NOT NULL AND p.user_id IS NOT NULL))"
        )
        .select_one()
        .await?;
        let mut expired = false;
        let mut success = false;
        if sub.is_none() {
            db::query!("UPDATE web_push_outbox SET delivered_at=CURRENT_TIMESTAMP,lease_until=NULL WHERE id={id}")
                .statement()
                .await?;
            continue;
        }
        if let Some(sub) = sub {
            let endpoint: String = sub.try_get("endpoint")?;
            let p256dh: String = sub.try_get("p256dh")?;
            let auth: String = sub.try_get("auth")?;
            if web_push::allowed_endpoint(&endpoint) {
                if let Ok(subscription) = Subscription::new(endpoint, &p256dh, &auth) {
                    let kind: String = sub.try_get("notification_type")?;
                    let (title, body, url) = notification_content(&kind);
                    let payload = serde_json::json!({"title":title,"body":body,"url":url,"id":id}).to_string();
                    if let Ok(report) = client.send(&subscription, payload.as_bytes(), &Options::new()).await {
                        success = report.is_success();
                        expired = report.is_expired();
                    }
                }
            }
        }
        if expired {
            db::query!("DELETE FROM user_push_subscriptions WHERE id={subscription_id} AND app_origin='ems2-rust'")
                .statement()
                .await?;
        } else if success {
            db::query!("UPDATE web_push_outbox SET delivered_at=CURRENT_TIMESTAMP,lease_until=NULL WHERE id={id}")
                .statement()
                .await?;
            delivered += 1;
        } else if attempts >= 5 {
            db::query!("UPDATE web_push_outbox SET failed_at=CURRENT_TIMESTAMP,lease_until=NULL WHERE id={id}")
                .statement()
                .await?;
        } else {
            let delay = 15 * (1_i32 << attempts.min(5));
            db::query!("UPDATE web_push_outbox SET available_at=CURRENT_TIMESTAMP+make_interval(secs => {delay}),lease_until=NULL WHERE id={id}")
                .statement().await?;
        }
    }
    console.info(format!("Web Push terkirim: {delivered}."));
    Ok(())
}
