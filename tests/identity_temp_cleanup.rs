#[test]
fn command_only_scans_approved_temporary_files_and_redacts_output() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("ems2-identity-cli-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(directory.join("citizen_id")).expect("direktori fixture sintetis dapat dibuat");
    std::fs::write(directory.join("tmp_new123.jpg"), b"synthetic").expect("berkas fixture sintetis dapat dibuat");
    std::fs::write(directory.join("citizen_id.jpg"), b"synthetic").expect("berkas yang bukan sementara dapat dibuat");
    std::fs::write(directory.join("citizen_id/tmp_nested123.jpg"), b"synthetic")
        .expect("berkas bersarang dapat dibuat");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("identity:cleanup-temp")
        .env("EMS2_IDENTITY_TEMP_DIR", &directory)
        .output()
        .expect("perintah Rust dapat dijalankan");

    assert!(
        output.status.success(),
        "perintah pembersihan gagal: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("deleted=0, skipped_under_24h=1"));
    assert!(!stdout.contains(directory.to_string_lossy().as_ref()));
    assert!(directory.join("tmp_new123.jpg").exists());
    assert!(directory.join("citizen_id.jpg").exists());
    assert!(directory.join("citizen_id/tmp_nested123.jpg").exists());
    std::fs::remove_dir_all(directory).expect("direktori fixture dapat dibersihkan");
}
