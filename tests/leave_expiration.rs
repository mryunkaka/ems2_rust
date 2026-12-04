async fn create_leave_tables() -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL, cuti_status VARCHAR(20) NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL, cuti_days_total INT NULL, cuti_approved_by INT NULL, cuti_approved_at DATETIME NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE account_update_logs (id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, target_user_id INT NOT NULL, target_name VARCHAR(100) NOT NULL, editor_user_id INT NULL, editor_name VARCHAR(100) NULL, editor_role VARCHAR(100) NULL, action_type VARCHAR(50) NOT NULL DEFAULT 'edit', summary VARCHAR(255) NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)"
    )
    .update()
    .await?;
    Ok(())
}

#[test]
fn command_expires_only_completed_leave_and_writes_an_atomic_audit_entry() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let application = app::testing::create();
        application.scope(async || run_expiration_test().await).await
    })
}

async fn run_expiration_test() -> laravel::Result<()> {
    laravel::db::default_connection()?
        .transaction(async |_tx| Ok(()))
        .await?;
    create_leave_tables().await?;
    let today = laravel::now().in_tz("Asia/Jakarta")?.format("%Y-%m-%d");
    let active = "active";
    let expired_name = "Synthetic Expired Leave";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, cuti_status, cuti_start_date, cuti_end_date, cuti_days_total, cuti_approved_by, cuti_approved_at) VALUES ({expired_name}, {active}, DATE_SUB(DATE({today}), INTERVAL 3 DAY), DATE_SUB(DATE({today}), INTERVAL 1 DAY), 3, 9, NOW())"
    )
    .insert()
    .await?;
    let today_name = "Synthetic Leave Ending Today";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, cuti_status, cuti_start_date, cuti_end_date, cuti_days_total) VALUES ({today_name}, {active}, DATE({today}), DATE({today}), 1)"
    )
    .insert()
    .await?;
    let future_name = "Synthetic Future Leave";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, cuti_status, cuti_start_date, cuti_end_date, cuti_days_total) VALUES ({future_name}, {active}, DATE({today}), DATE_ADD(DATE({today}), INTERVAL 2 DAY), 3)"
    )
    .insert()
    .await?;

    let database_name: String = laravel::db::query!("SELECT DATABASE() AS name")
        .scalar()
        .await?
        .expect("tes memakai database terisolasi");
    let configured_url = std::env::var("DATABASE_URL").expect("URL database tes disediakan");
    let (url_prefix, _) = configured_url
        .rsplit_once('/')
        .expect("URL MySQL memiliki nama database");
    let test_url = format!("{url_prefix}/{database_name}");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("hr:expire-leave")
        .env("DB_CONNECTION", "mysql")
        .env("DATABASE_URL", test_url)
        .output()
        .expect("perintah Rust dapat dijalankan");
    assert!(
        output.status.success(),
        "perintah cuti gagal: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Status cuti diperbarui: 1 akun."),
        "keluaran hanya memuat jumlah akun yang diproses"
    );

    let expired = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_rh WHERE full_name = {expired_name} AND cuti_status = 'inactive' AND cuti_start_date IS NULL AND cuti_end_date IS NULL AND cuti_days_total IS NULL AND cuti_approved_by IS NULL AND cuti_approved_at IS NULL"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default();
    assert_eq!(expired, 1);
    let untouched = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_rh WHERE full_name IN ({today_name}, {future_name}) AND cuti_status = 'active' AND cuti_end_date IS NOT NULL"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default();
    assert_eq!(untouched, 2);
    let audits = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM account_update_logs WHERE target_name = {expired_name} AND action_type = 'cuti_expired'"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default();
    assert_eq!(audits, 1);

    Ok(())
}
use laravel::time::Dates;
