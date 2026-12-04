use laravel::console::{Console, command};
use laravel::db;
use laravel::time::Dates;

#[derive(laravel::db::FromRow)]
struct ExpiredLeaveCandidate {
    id: i64,
}

#[derive(laravel::db::FromRow)]
struct LockedLeave {
    full_name: String,
}

/// Mereset cuti yang berakhir sebelum hari ini dan mencatatnya ke audit HR yang tersedia.
#[command("hr:expire-leave")]
async fn expire_leave(console: &mut Console) -> laravel::Result<()> {
    let today = laravel::now().in_tz("Asia/Jakarta")?.format("%Y-%m-%d");
    let candidates = db::query!(
        "SELECT id FROM user_rh WHERE cuti_status = 'active' AND cuti_end_date IS NOT NULL AND DATE(cuti_end_date) < DATE({today}) ORDER BY id"
    )
    .select_as::<ExpiredLeaveCandidate>()
    .await?;

    let mut updated = 0_u64;
    for candidate in candidates {
        let user_id = candidate.id;
        let connection = db::default_connection()?;
        let changed = connection
            .transaction(async |tx| {
            let current = db::query!(
                tx,
                "SELECT full_name FROM user_rh WHERE id = {user_id} AND cuti_status = 'active' AND cuti_end_date IS NOT NULL AND DATE(cuti_end_date) < DATE({today}) FOR UPDATE"
            )
            .select_one_as::<LockedLeave>()
            .await?;
            let Some(current) = current else {
                return Ok(false);
            };

            db::query!(
                tx,
                "UPDATE user_rh SET cuti_status = 'inactive', cuti_start_date = NULL, cuti_end_date = NULL, cuti_days_total = NULL, cuti_approved_by = NULL, cuti_approved_at = NULL WHERE id = {user_id}"
            )
            .update()
            .await?;

            db::query!(
                tx,
                "INSERT INTO account_update_logs (target_user_id, target_name, editor_user_id, editor_name, editor_role, action_type, summary, created_at) VALUES ({user_id}, {current.full_name}, NULL, 'EMS2 Scheduler', 'System', 'cuti_expired', 'Masa cuti berakhir; status cuti direset otomatis.', NOW())"
            )
            .insert()
            .await?;
            Ok(true)
            })
            .await?;
        if changed {
            updated += 1;
        }
    }

    // Keluaran hanya berisi agregat agar nama dan detail HR tidak masuk ke log proses.
    console.line(format!("Status cuti diperbarui: {updated} akun."));
    Ok(())
}
