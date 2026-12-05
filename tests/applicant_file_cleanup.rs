fn test_database_url(database_name: &str) -> String {
    let configured_url = std::env::var("DATABASE_URL").expect("URL database uji terisolasi disediakan");
    let (url_prefix, _) = configured_url
        .rsplit_once('/')
        .expect("URL MySQL memiliki nama database");
    format!("{url_prefix}/{database_name}")
}

#[test]
fn manual_command_removes_only_unreferenced_direct_applicant_files() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let application = app::testing::create();
        application.scope(run_test).await
    })
}

async fn run_test() -> laravel::Result<()> {
    let database_name: String = laravel::db::query!("SELECT DATABASE() AS name")
        .scalar()
        .await?
        .expect("tes berjalan pada database sintetis");
    let database_url = test_database_url(&database_name);

    laravel::db::query!("DROP TABLE IF EXISTS medical_applicants")
        .update()
        .await?;
    laravel::db::query!(
        "CREATE TABLE medical_applicants (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, ic_phone VARCHAR(50) NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!("INSERT INTO medical_applicants (id, ic_phone) VALUES (1, '5550000010')")
        .insert()
        .await?;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("ems2-applicant-cleanup-test-{}-{nonce}", std::process::id()));
    let outside = root.with_extension("outside");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&outside)?;
    let existing = root.join("candidate_5550000010");
    let orphan = root.join("candidate_5550000099");
    let incomplete = root.join("candidate_5550000088");
    let symlink = root.join("candidate_5550000077");
    std::fs::create_dir(&existing)?;
    std::fs::create_dir(&orphan)?;
    std::fs::create_dir(&incomplete)?;
    std::fs::write(existing.join("resume.pdf"), b"synthetic existing applicant")?;
    std::fs::write(orphan.join("resume.pdf"), b"synthetic orphan")?;
    std::fs::write(incomplete.join("README"), b"synthetic extensionless")?;
    std::fs::write(outside.join("resume.pdf"), b"synthetic outside")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &symlink)?;

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("recruitment:cleanup-orphaned-files")
        .env("DB_CONNECTION", "mysql")
        .env("DATABASE_URL", &database_url)
        .env("EMS2_APPLICANTS_DIR", &root)
        .output()?;

    assert!(
        output.status.success(),
        "perintah cleanup gagal: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("deleted_folders=1, errors=0"));
    assert!(!stdout.contains("555000"));
    assert!(!stdout.contains(root.to_string_lossy().as_ref()));
    assert!(!orphan.exists());
    assert!(existing.join("resume.pdf").exists());
    assert!(incomplete.join("README").exists());
    assert!(outside.join("resume.pdf").exists());
    #[cfg(unix)]
    assert!(std::fs::symlink_metadata(&symlink)?.file_type().is_symlink());

    std::fs::remove_dir_all(&root)?;
    std::fs::remove_dir_all(&outside)?;
    laravel::db::query!("DROP TABLE IF EXISTS medical_applicants")
        .update()
        .await?;
    Ok(())
}
