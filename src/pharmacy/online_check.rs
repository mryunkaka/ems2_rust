use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use laravel::db;
use reqwest::Client;
use serde::Serialize;
use web_push::{
    ContentEncoding, SubscriptionInfo, VapidSignatureBuilder, WebPushClient, WebPushError, WebPushMessage,
    WebPushMessageBuilder, request_builder,
};

struct RustlsWebPushClient(Client);

impl RustlsWebPushClient {
    fn new() -> Result<Self, reqwest::Error> {
        Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map(Self)
    }
}

#[async_trait::async_trait]
impl WebPushClient for RustlsWebPushClient {
    async fn send(&self, message: WebPushMessage) -> Result<(), WebPushError> {
        let request = request_builder::build_request::<Vec<u8>>(message);
        let mut outgoing = self.0.request(reqwest::Method::POST, request.uri().to_string());
        for (name, value) in request.headers() {
            outgoing = outgoing.header(name.as_str(), value.as_bytes());
        }
        let response = outgoing
            .body(request.body().clone())
            .send()
            .await
            .map_err(|_| WebPushError::Unspecified)?;
        let status =
            http::StatusCode::from_u16(response.status().as_u16()).map_err(|_| WebPushError::InvalidResponse)?;
        let mut body = Vec::new();
        let mut response = response;
        while let Some(chunk) = response.chunk().await.map_err(|_| WebPushError::Unspecified)? {
            if body.len().saturating_add(chunk.len()) > 64 * 1024 {
                return Err(WebPushError::ResponseTooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        request_builder::parse_response(status, body)
    }
}

#[derive(Default)]
pub struct OnlineCheckReport {
    pub max_duty_offline: u64,
    pub idle_warnings: u64,
    pub deadline_offline: u64,
    pub sessions_closed: u64,
    pub notifications_deleted: u64,
    pub pushes_sent: u64,
    pub pushes_failed: u64,
    pub pushes_skipped: u64,
    pub activities_cleaned: u64,
    pub quiz_questions_cleaned: u64,
    pub cleanup_skipped: bool,
    pub cleanup_failed: bool,
}

#[derive(Debug, Clone, laravel::db::FromRow)]
struct PharmacyUser {
    user_id: i64,
    full_name: String,
}

#[derive(Debug, Clone, laravel::db::FromRow)]
struct PushSubscription {
    endpoint: String,
    p256dh: String,
    auth: String,
}

#[derive(Debug, Clone, Copy)]
enum PushKind {
    IdleWarning,
    Offline,
}

#[derive(Default)]
struct PushBatch {
    idle_warning: Vec<PharmacyUser>,
    offline: Vec<PharmacyUser>,
}

#[derive(Serialize)]
struct PushPayload<'a> {
    title: &'a str,
    body: &'a str,
    icon: &'static str,
    url: &'static str,
}

pub async fn run() -> laravel::Result<OnlineCheckReport> {
    let configured_timezone = std::env::var("DB_TIMEZONE").unwrap_or_else(|_| "+07:00".to_owned());
    let timezone_seconds = crate::config::timezone::parse_timezone_offset(&configured_timezone)
        .ok_or_else(|| laravel::Error::new(500, std::io::Error::other("Invalid DB_TIMEZONE; expected ±HH:MM.")))?;
    let (mut report, push_batch) = process_database_transitions(timezone_seconds).await?;
    deliver_push_notifications(&push_batch, &mut report).await;
    Ok(report)
}

async fn process_database_transitions(timezone_seconds: i64) -> laravel::Result<(OnlineCheckReport, PushBatch)> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            let max_duty_minutes: Option<i64> = db::query!(
                tx,
                "SELECT max_duty_minutes FROM farmasi_online_settings ORDER BY id ASC LIMIT 1"
            )
            .scalar()
            .await?;
            let max_duty_seconds = max_duty_minutes.unwrap_or_default().max(0).saturating_mul(60);
            let mut report = OnlineCheckReport::default();
            let mut push_batch = PushBatch::default();

            if max_duty_seconds > 0 {
                let expired_users = db::query!(
                    tx,
                    "SELECT DISTINCT ufs.user_id, COALESCE(ur.full_name, 'Medis') AS full_name FROM user_farmasi_status ufs INNER JOIN user_farmasi_sessions s ON s.user_id = ufs.user_id AND s.session_end IS NULL INNER JOIN user_rh ur ON ur.id = ufs.user_id WHERE ufs.status = 'online' AND TIMESTAMPDIFF(SECOND, s.session_start, DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND)) >= {max_duty_seconds}"
                )
                .select_as::<PharmacyUser>()
                .await?;

                for user in expired_users {
                    let user_id = user.user_id;
                    let status_updated = db::query!(
                        tx,
                        "UPDATE user_farmasi_status SET status = 'offline', auto_offline_at = DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND), current_session_number = 0, updated_at = DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND) WHERE user_id = {user_id} AND status = 'online'"
                    )
                    .update()
                    .await?;
                    if status_updated == 0 {
                        continue;
                    }

                    let sessions_closed = db::query!(
                        tx,
                        "UPDATE user_farmasi_sessions SET session_end = DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND), duration_seconds = TIMESTAMPDIFF(SECOND, session_start, DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND)), end_reason = 'auto_offline', ended_by_user_id = user_id WHERE user_id = {user_id} AND session_end IS NULL"
                    )
                    .update()
                    .await?;
                    report.sessions_closed += sessions_closed;
                    insert_activity(
                        tx,
                        user_id,
                        &user.full_name,
                        "auto_offline",
                        "Auto OFFLINE oleh sistem (maksimal waktu jaga tercapai)",
                    )
                    .await?;
                    insert_offline_inbox(
                        tx,
                        user_id,
                        timezone_seconds,
                        "Sistem mengubah status Anda menjadi OFFLINE karena batas maksimal waktu jaga telah tercapai.\n\nSilakan ONLINE kembali jika masih bertugas dan cooldown sudah selesai.",
                    )
                    .await?;
                    push_batch.offline.push(user);
                    report.max_duty_offline += 1;
                }
            }

            let idle_users = db::query!(
                tx,
                "SELECT ufs.user_id, COALESCE(ur.full_name, 'Medis') AS full_name FROM user_farmasi_status ufs INNER JOIN user_rh ur ON ur.id = ufs.user_id WHERE ufs.status = 'online' AND ufs.last_activity_at <= DATE_SUB(DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND), INTERVAL 30 MINUTE) AND ufs.auto_offline_at IS NULL"
            )
            .select_as::<PharmacyUser>()
            .await?;
            for user in idle_users {
                let user_id = user.user_id;
                let updated = db::query!(
                    tx,
                    "UPDATE user_farmasi_status SET auto_offline_at = DATE_ADD(DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND), INTERVAL 2 MINUTE) WHERE user_id = {user_id} AND status = 'online' AND auto_offline_at IS NULL AND last_activity_at <= DATE_SUB(DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND), INTERVAL 30 MINUTE)"
                )
                .update()
                .await?;
                if updated == 0 {
                    continue;
                }

                db::query!(
                    tx,
                    "INSERT INTO user_farmasi_notifications (user_id, type, message, created_at) VALUES ({user_id}, 'check_online', '⏳ Apakah Anda masih online dan siap melayani farmasi?', DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND))"
                )
                .insert()
                .await?;
                push_batch.idle_warning.push(user);
                report.idle_warnings += 1;
            }

            let expired_deadlines = db::query!(
                tx,
                "SELECT ufs.user_id, COALESCE(ur.full_name, 'Medis') AS full_name FROM user_farmasi_status ufs INNER JOIN user_rh ur ON ur.id = ufs.user_id WHERE ufs.status = 'online' AND ufs.auto_offline_at IS NOT NULL AND ufs.auto_offline_at <= DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND)"
            )
            .select_as::<PharmacyUser>()
            .await?;
            for user in expired_deadlines {
                let user_id = user.user_id;
                let status_updated = db::query!(
                    tx,
                    "UPDATE user_farmasi_status SET status = 'offline', updated_at = DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND) WHERE user_id = {user_id} AND status = 'online' AND auto_offline_at IS NOT NULL AND auto_offline_at <= DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND)"
                )
                .update()
                .await?;
                if status_updated == 0 {
                    continue;
                }

                insert_activity(tx, user_id, &user.full_name, "offline", "Auto OFFLINE oleh sistem (idle)")
                    .await?;
                insert_offline_inbox(
                    tx,
                    user_id,
                    timezone_seconds,
                    "Sistem mengubah status Anda menjadi OFFLINE karena tidak ada aktivitas.\n\nSilakan ONLINE kembali jika masih bertugas.",
                )
                .await?;
                push_batch.offline.push(user);
                report.deadline_offline += 1;
            }

            report.sessions_closed += db::query!(
                tx,
                "UPDATE user_farmasi_sessions s INNER JOIN user_farmasi_status u ON u.user_id = s.user_id SET s.session_end = DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND), s.duration_seconds = TIMESTAMPDIFF(SECOND, s.session_start, DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND)), s.end_reason = 'auto_offline', s.ended_by_user_id = s.user_id WHERE s.session_end IS NULL AND u.status = 'offline'"
            )
            .update()
            .await?;
            report.notifications_deleted = db::query!(
                tx,
                "DELETE n FROM user_farmasi_notifications n INNER JOIN user_farmasi_status s ON s.user_id = n.user_id WHERE s.status = 'offline'"
            )
            .delete()
            .await?;

            Ok((report, push_batch))
        })
        .await
}

async fn insert_activity(
    tx: &mut laravel::db::AnyTransaction<'_>,
    user_id: i64,
    full_name: &str,
    activity_type: &str,
    description: &str,
) -> laravel::Result<()> {
    db::query!(
        tx,
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ({activity_type}, {user_id}, {full_name}, {description})"
    )
    .insert()
    .await?;
    Ok(())
}

async fn insert_offline_inbox(
    tx: &mut laravel::db::AnyTransaction<'_>,
    user_id: i64,
    timezone_seconds: i64,
    message: &str,
) -> laravel::Result<()> {
    let title = "Status Anda OFFLINE";
    db::query!(
        tx,
        "INSERT INTO user_inbox (user_id, title, message, type, is_read, created_at) VALUES ({user_id}, {title}, {message}, 'system', 0, DATE_ADD(UTC_TIMESTAMP(), INTERVAL {timezone_seconds} SECOND))"
    )
    .insert()
    .await?;
    Ok(())
}

async fn deliver_push_notifications(batch: &PushBatch, report: &mut OnlineCheckReport) {
    if batch.idle_warning.is_empty() && batch.offline.is_empty() {
        return;
    }

    let app_config = laravel::config();
    let config = app_config.section::<crate::config::services::WebPush>();
    let (Some(subject), Some(public_key), Some(private_key)) = (
        config.subject.as_deref(),
        config.public_key.as_deref(),
        config.private_key.as_deref(),
    ) else {
        report.pushes_skipped = (batch.idle_warning.len() + batch.offline.len()) as u64;
        tracing::warn!("Farmasi Web Push skipped: VAPID environment is incomplete.");
        return;
    };

    let client = match RustlsWebPushClient::new() {
        Ok(client) => client,
        Err(_) => {
            report.pushes_failed = (batch.idle_warning.len() + batch.offline.len()) as u64;
            tracing::warn!("Farmasi Web Push client initialization failed; details redacted.");
            return;
        }
    };

    for user in &batch.idle_warning {
        send_to_user(
            &client,
            user.user_id,
            PushKind::IdleWarning,
            subject,
            public_key,
            private_key,
            report,
        )
        .await;
    }
    for user in &batch.offline {
        send_to_user(
            &client,
            user.user_id,
            PushKind::Offline,
            subject,
            public_key,
            private_key,
            report,
        )
        .await;
    }
}

async fn send_to_user(
    client: &RustlsWebPushClient,
    user_id: i64,
    kind: PushKind,
    subject: &str,
    public_key: &str,
    private_key: &str,
    report: &mut OnlineCheckReport,
) {
    let subscriptions =
        match db::query!("SELECT endpoint, p256dh, auth FROM user_push_subscriptions WHERE user_id = {user_id}")
            .select_as::<PushSubscription>()
            .await
        {
            Ok(subscriptions) => subscriptions,
            Err(_) => {
                tracing::warn!("Farmasi Web Push subscription lookup failed; details redacted.");
                report.pushes_failed += 1;
                return;
            }
        };

    for subscription in subscriptions {
        match send_subscription(client, &subscription, kind, subject, public_key, private_key).await {
            Ok(()) => report.pushes_sent += 1,
            Err(()) => {
                report.pushes_failed += 1;
                tracing::warn!("Farmasi Web Push delivery failed; endpoint details redacted.");
            }
        }
    }
}

async fn send_subscription(
    client: &RustlsWebPushClient,
    subscription: &PushSubscription,
    kind: PushKind,
    subject: &str,
    public_key: &str,
    private_key: &str,
) -> Result<(), ()> {
    if !allowed_push_endpoint(&subscription.endpoint) {
        return Err(());
    }

    let info = SubscriptionInfo::new(
        subscription.endpoint.clone(),
        subscription.p256dh.clone(),
        subscription.auth.clone(),
    );
    let signature_builder = VapidSignatureBuilder::from_base64_no_sub(private_key).map_err(|_| ())?;
    let configured_public_key = URL_SAFE_NO_PAD.decode(public_key).map_err(|_| ())?;
    if signature_builder.get_public_key() != configured_public_key {
        return Err(());
    }
    let mut signature = signature_builder.add_sub_info(&info);
    signature.add_claim("sub", subject);
    let signature = signature.build().map_err(|_| ())?;
    let payload = match kind {
        PushKind::IdleWarning => PushPayload {
            title: "⏳ Masih Online?",
            body: "Tidak ada aktivitas terdeteksi. Status Anda akan OFFLINE dalam ±2 menit.",
            icon: "/assets/img/ems-icon.png",
            url: "/dashboard/rekap_farmasi.php",
        },
        PushKind::Offline => PushPayload {
            title: "🔴 Status Anda OFFLINE",
            body: "Sistem otomatis mengubah status Anda menjadi OFFLINE karena tidak ada aktivitas.",
            icon: "/assets/img/ems-icon.png",
            url: "/dashboard/rekap_farmasi.php",
        },
    };
    let payload = serde_json::to_vec(&payload).map_err(|_| ())?;
    let mut message = WebPushMessageBuilder::new(&info);
    message.set_ttl(300);
    message.set_payload(ContentEncoding::Aes128Gcm, &payload);
    message.set_vapid_signature(signature);
    let message = message.build().map_err(|_| ())?;
    client.send(message).await.map_err(|_| ())
}

pub(crate) fn allowed_push_endpoint(endpoint: &str) -> bool {
    let Ok(url) = url::Url::parse(endpoint) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return false;
    }
    matches!(
        url.host_str(),
        Some("fcm.googleapis.com" | "updates.push.services.mozilla.com" | "web.push.apple.com")
    ) || url.host_str().is_some_and(|host| host.ends_with(".notify.windows.com"))
}

#[cfg(test)]
mod tests {
    use super::allowed_push_endpoint;

    #[test]
    fn push_endpoints_require_https_and_a_known_browser_push_service() {
        assert!(allowed_push_endpoint("https://fcm.googleapis.com/fcm/send/example"));
        assert!(allowed_push_endpoint(
            "https://updates.push.services.mozilla.com/wpush/v2/example"
        ));
        assert!(allowed_push_endpoint("https://web.push.apple.com/example"));
        assert!(allowed_push_endpoint("https://wns2.example.notify.windows.com/example"));
        assert!(!allowed_push_endpoint("http://fcm.googleapis.com/fcm/send/example"));
        assert!(!allowed_push_endpoint("https://127.0.0.1/internal"));
        assert!(!allowed_push_endpoint("https://fcm.googleapis.com.example.net/send"));
        assert!(!allowed_push_endpoint("https://user@fcm.googleapis.com/send"));
    }
}
