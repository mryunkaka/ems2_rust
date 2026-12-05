use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use std::fs;
use std::os::unix::fs::symlink;

fn inbox_test_app() -> Application {
    let database_url = std::env::var("EMS2_INBOX_TEST_DATABASE_URL")
        .expect("EMS2_INBOX_TEST_DATABASE_URL must point to isolated synthetic inbox fixtures");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_inbox_test"),
        "inbox fixtures may only use loopback ems2_inbox_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user(id: i64, division: &str) -> User {
    User {
        id,
        full_name: format!("Synthetic Inbox User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS medical_record_supporting_images, medical_records, forensic_private_access_grants, user_rh, disciplinary_case_attachments, disciplinary_cases, disciplinary_warning_letter_attachments, disciplinary_warning_letters, secretary_file_record_attachments, secretary_file_records, secretary_visit_agenda_attachments, secretary_visit_agendas, secretary_internal_coordination_attachments, secretary_internal_coordinations, secretary_confidential_letter_attachments, secretary_confidential_letters, reimbursements, applicant_documents, document_files, police_partnership_records, restaurant_consumptions, outgoing_letter_attachments, outgoing_letters, incoming_letter_attachments, meeting_minutes_attachments, user_inbox_state, incoming_letters, meeting_minutes, user_inbox")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_inbox (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id BIGINT UNSIGNED NOT NULL, title VARCHAR(150) NOT NULL, message TEXT NOT NULL, type VARCHAR(50) NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, created_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_inbox (id, user_id, title, message) VALUES (100, 42, 'Synthetic own', 'Fixture'), (101, 43, 'Synthetic other', 'Fixture')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE incoming_letters (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, target_user_id BIGINT UNSIGNED NOT NULL, letter_code VARCHAR(80) NULL, institution_name VARCHAR(255) NULL, sender_name VARCHAR(150) NULL, sender_phone VARCHAR(50) NULL, meeting_topic TEXT NULL, appointment_date DATE NULL, appointment_time TIME NULL, target_name_snapshot VARCHAR(150) NULL, target_role_snapshot VARCHAR(150) NULL, notes TEXT NULL, division_scope VARCHAR(100) NULL, submitted_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO incoming_letters (id, target_user_id, letter_code, institution_name, division_scope, submitted_at) VALUES (201, 42, 'SYN-201', 'Synthetic <Clinic>', 'All Divisi', NOW()), (202, 43, 'SYN-202', 'Synthetic Medical', 'Medis', NOW()), (203, 42, 'SYN-203', 'Synthetic Executive', 'Executive', NOW()), (206, 42, 'SYN-206', 'Synthetic Hidden', 'Medis', NOW()), (207, 42, 'SYN-207', 'Synthetic Old', 'All Divisi', DATE_SUB(NOW(), INTERVAL 15 DAY))")
        .insert().await?;
    laravel::db::query!("CREATE TABLE incoming_letter_attachments (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, incoming_letter_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL, file_name VARCHAR(255) NULL, sort_order INT NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!(
        "CREATE TABLE outgoing_letters (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, division_scope VARCHAR(100) NULL)"
    )
    .update()
    .await?;
    laravel::db::query!("CREATE TABLE outgoing_letter_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, outgoing_letter_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE meeting_minutes (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, meeting_title VARCHAR(255) NULL, meeting_date DATE NULL, meeting_time TIME NULL, division_scope VARCHAR(100) NULL, participants TEXT NULL, summary TEXT NULL, decisions TEXT NULL, follow_up TEXT NULL, created_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO meeting_minutes (id, meeting_title, division_scope, created_at) VALUES (301, 'Synthetic all division', 'All Divisi', NOW()), (302, 'Synthetic medical', 'Medis', NOW()), (303, 'Synthetic executive', 'Executive', NOW()), (306, 'Synthetic hidden', 'Medis', NOW()), (307, 'Synthetic old', 'All Divisi', DATE_SUB(NOW(), INTERVAL 15 DAY))")
        .insert().await?;
    laravel::db::query!("CREATE TABLE meeting_minutes_attachments (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, meeting_minutes_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL, file_name VARCHAR(255) NULL, sort_order INT NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!("CREATE TABLE reimbursements (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, receipt_file VARCHAR(255) NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE applicant_documents (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE document_files (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE restaurant_consumptions (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, ktp_file VARCHAR(255) NULL, recipient_user_id BIGINT NULL, created_by BIGINT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE police_partnership_records (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, badge_file_path VARCHAR(255) NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_file_records (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, owner_division VARCHAR(120) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_file_record_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, record_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_visit_agendas (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, owner_division VARCHAR(120) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_visit_agenda_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, agenda_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_internal_coordinations (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, owner_division VARCHAR(120) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_internal_coordination_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, coordination_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_confidential_letters (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, owner_division VARCHAR(120) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE secretary_confidential_letter_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, letter_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!(
        "CREATE TABLE disciplinary_cases (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, subject_user_id BIGINT NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!("CREATE TABLE disciplinary_case_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, case_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE disciplinary_warning_letters (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, subject_user_id BIGINT NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE disciplinary_warning_letter_attachments (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, warning_letter_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, file_ktp VARCHAR(255) NULL, dokumen_lainnya TEXT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE medical_records (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, ktp_file_path VARCHAR(255) NULL, mri_file_path VARCHAR(255) NULL, visum_letter_file_path VARCHAR(255) NULL, visibility_scope VARCHAR(40) NOT NULL DEFAULT 'standard', created_by BIGINT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE medical_record_supporting_images (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, medical_record_id BIGINT UNSIGNED NOT NULL, file_path VARCHAR(255) NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, medic_user_id BIGINT UNSIGNED NOT NULL, can_view_all TINYINT(1) NOT NULL DEFAULT 0, can_view_own TINYINT(1) NOT NULL DEFAULT 0, can_create TINYINT(1) NOT NULL DEFAULT 0, can_edit TINYINT(1) NOT NULL DEFAULT 0, can_delete TINYINT(1) NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_inbox_state (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id BIGINT UNSIGNED NOT NULL, item_type VARCHAR(32) NOT NULL, item_id BIGINT UNSIGNED NOT NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, is_deleted TINYINT(1) NOT NULL DEFAULT 0, read_at DATETIME NULL, deleted_at DATETIME NULL, UNIQUE KEY uniq_user_inbox_state (user_id, item_type, item_id))")
        .update().await?;
    laravel::db::query!("INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted) VALUES (42, 'incoming_letter', 201, 1, 0), (42, 'incoming_letter', 206, 0, 1), (42, 'meeting_minutes', 306, 0, 1)")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = inbox_test_app)]
async fn inbox_deletion_is_user_scoped_and_bulk_hides_only_visible_division_items(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;
    laravel::db::query!("INSERT INTO user_inbox (id, user_id, title, message, type, is_read, created_at) VALUES (102, 42, 'Synthetic old system', 'Fixture', 'system', 0, DATE_SUB(NOW(), INTERVAL 29 DAY)), (103, 42, 'Synthetic protected notice', 'Fixture', 'disciplinary_case', 0, DATE_SUB(NOW(), INTERVAL 29 DAY))")
        .insert().await?;
    fs::create_dir_all("storage/letters")?;
    let relative_file_path = format!("storage/letters/synthetic-inbox-{}.txt", std::process::id());
    fs::write(&relative_file_path, "synthetic secure attachment")?;
    let outside_file_path = format!("/tmp/ems2-secure-file-outside-{}.txt", std::process::id());
    let symlink_relative_path = format!("storage/letters/synthetic-escape-{}.txt", std::process::id());
    let reimbursement_path = format!("storage/reimbursements/synthetic-{}.txt", std::process::id());
    let unlinked_reimbursement_path = format!("storage/reimbursements/unlinked-{}.txt", std::process::id());
    let applicant_path = format!("storage/applicants/synthetic-{}.txt", std::process::id());
    let document_path = format!("storage/documents/synthetic-{}.txt", std::process::id());
    let identity_path = format!("storage/identity/synthetic-{}/identity.jpg", std::process::id());
    let restaurant_path = format!("storage/restaurant_ktp/synthetic-{}.jpg", std::process::id());
    let police_badge_path = format!("storage/police_badges/synthetic-{}.jpg", std::process::id());
    let outgoing_letter_path = format!("storage/letters/outgoing-{}.txt", std::process::id());
    let minutes_attachment_path = format!("storage/letters/minutes-{}.txt", std::process::id());
    let cooperation_input_path = format!(
        "storage/general_affair/cooperation_inputs/synthetic-{}.pdf",
        std::process::id()
    );
    let anniversary_path = format!(
        "storage/work_anniversary/{}{}_2026.jpg",
        std::process::id(),
        std::process::id()
    );
    let file_record_path = format!("storage/secretary/file_records/synthetic-{}.txt", std::process::id());
    let visit_agenda_path = format!("storage/secretary/visit_agendas/synthetic-{}.txt", std::process::id());
    let coordination_path = format!(
        "storage/secretary/internal_coordinations/synthetic-{}.txt",
        std::process::id()
    );
    let confidential_letter_path = format!(
        "storage/secretary/confidential_letters/synthetic-{}.txt",
        std::process::id()
    );
    let disciplinary_case_path = format!("storage/disciplinary/cases/synthetic-{}.txt", std::process::id());
    let warning_letter_path = format!(
        "storage/disciplinary/warning_letters/synthetic-{}.txt",
        std::process::id()
    );
    let other_subject_case_path = format!("storage/disciplinary/cases/other-subject-{}.txt", std::process::id());
    let other_subject_warning_path = format!(
        "storage/disciplinary/warning_letters/other-subject-{}.txt",
        std::process::id()
    );
    let own_user_document_path = format!("storage/user_docs/synthetic-own-{}.txt", std::process::id());
    let other_user_document_path = format!("storage/user_docs/synthetic-other-{}.txt", std::process::id());
    let additional_user_document_path = format!("storage/user_docs/synthetic-additional-{}.txt", std::process::id());
    let standard_medical_path = format!("storage/medical_records/synthetic-standard-{}.txt", std::process::id());
    let private_own_medical_path = format!(
        "storage/medical_records/synthetic-private-own-{}.txt",
        std::process::id()
    );
    let private_other_medical_path = format!(
        "storage/medical_records/synthetic-private-other-{}.txt",
        std::process::id()
    );
    let private_supporting_path = format!(
        "storage/medical_records/synthetic-private-supporting-{}.txt",
        std::process::id()
    );
    let private_capability_path = format!(
        "storage/medical_records/synthetic-private-capability-{}.txt",
        std::process::id()
    );
    fs::create_dir_all("storage/reimbursements")?;
    fs::create_dir_all("storage/applicants")?;
    fs::create_dir_all("storage/documents")?;
    fs::create_dir_all(format!("storage/identity/synthetic-{}", std::process::id()))?;
    fs::create_dir_all("storage/restaurant_ktp")?;
    fs::create_dir_all("storage/police_badges")?;
    fs::create_dir_all("storage/general_affair/cooperation_inputs")?;
    fs::create_dir_all("storage/work_anniversary")?;
    fs::create_dir_all("storage/secretary/file_records")?;
    fs::create_dir_all("storage/secretary/visit_agendas")?;
    fs::create_dir_all("storage/secretary/internal_coordinations")?;
    fs::create_dir_all("storage/secretary/confidential_letters")?;
    fs::create_dir_all("storage/disciplinary/cases")?;
    fs::create_dir_all("storage/disciplinary/warning_letters")?;
    fs::create_dir_all("storage/user_docs")?;
    fs::create_dir_all("storage/medical_records")?;
    fs::write(&outside_file_path, "synthetic outside storage")?;
    symlink(&outside_file_path, &symlink_relative_path)?;
    fs::write(&reimbursement_path, "synthetic reimbursement")?;
    fs::write(&unlinked_reimbursement_path, "synthetic unlinked reimbursement")?;
    fs::write(&applicant_path, "synthetic application")?;
    fs::write(&document_path, "synthetic library document")?;
    fs::write(&identity_path, "synthetic identity document")?;
    fs::write(&restaurant_path, "synthetic restaurant identity")?;
    fs::write(&police_badge_path, "synthetic police badge")?;
    fs::write(&outgoing_letter_path, "synthetic outgoing letter")?;
    fs::write(&minutes_attachment_path, "synthetic minutes attachment")?;
    fs::write(&cooperation_input_path, "synthetic cooperation input")?;
    fs::write(&anniversary_path, "synthetic anniversary")?;
    fs::write(&file_record_path, "synthetic secretary file")?;
    fs::write(
        "storage/secretary/file_records/other-division.txt",
        "synthetic restricted secretary file",
    )?;
    fs::write(&visit_agenda_path, "synthetic visit agenda")?;
    fs::write(&coordination_path, "synthetic internal coordination")?;
    fs::write(&confidential_letter_path, "synthetic confidential letter")?;
    fs::write(&disciplinary_case_path, "synthetic disciplinary case")?;
    fs::write(&warning_letter_path, "synthetic warning letter")?;
    fs::write(&other_subject_case_path, "synthetic other subject case")?;
    fs::write(&other_subject_warning_path, "synthetic other subject warning")?;
    fs::write(&own_user_document_path, "synthetic own user document")?;
    fs::write(&other_user_document_path, "synthetic other user document")?;
    fs::write(&additional_user_document_path, "synthetic additional user document")?;
    fs::write(&standard_medical_path, "synthetic standard medical record")?;
    fs::write(&private_own_medical_path, "synthetic private own medical record")?;
    fs::write(&private_other_medical_path, "synthetic private other medical record")?;
    fs::write(&private_supporting_path, "synthetic private supporting image")?;
    fs::write(&private_capability_path, "synthetic private capability grant")?;
    laravel::db::query!("INSERT INTO incoming_letter_attachments (id, incoming_letter_id, file_path, file_name) VALUES (1, 202, {relative_file_path}, 'Synthetic attachment.txt')")
        .insert().await?;
    laravel::db::query!("INSERT INTO incoming_letter_attachments (id, incoming_letter_id, file_path, file_name) VALUES (2, 202, {symlink_relative_path}, 'Synthetic escape.txt')")
        .insert().await?;
    laravel::db::query!("INSERT INTO reimbursements (id, receipt_file) VALUES (1, {reimbursement_path})")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO applicant_documents (id, file_path) VALUES (1, {applicant_path})")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO document_files (id, file_path) VALUES (1, {document_path})")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO outgoing_letters (id, division_scope) VALUES (1, 'Medis')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO outgoing_letter_attachments (id, outgoing_letter_id, file_path) VALUES (1, 1, {outgoing_letter_path})")
        .insert().await?;
    laravel::db::query!("INSERT INTO meeting_minutes_attachments (id, meeting_minutes_id, file_path, file_name) VALUES (1, 302, {minutes_attachment_path}, 'Synthetic minutes.txt')")
        .insert().await?;
    laravel::db::query!("INSERT INTO restaurant_consumptions (id, ktp_file, recipient_user_id, created_by) VALUES (1, {restaurant_path}, 42, 43)")
        .insert().await?;
    laravel::db::query!("INSERT INTO police_partnership_records (id, badge_file_path) VALUES (1, {police_badge_path})")
        .insert()
        .await?;
    laravel::db::query!(
        "INSERT INTO secretary_file_records (id, owner_division) VALUES (1, 'Medical'), (2, 'Executive')"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO secretary_file_record_attachments (id, record_id, file_path) VALUES (1, 1, {file_record_path}), (2, 2, 'storage/secretary/file_records/other-division.txt')")
        .insert().await?;
    laravel::db::query!("INSERT INTO secretary_visit_agendas (id, owner_division) VALUES (1, 'Medis')")
        .insert()
        .await?;
    laravel::db::query!(
        "INSERT INTO secretary_visit_agenda_attachments (id, agenda_id, file_path) VALUES (1, 1, {visit_agenda_path})"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO secretary_internal_coordinations (id, owner_division) VALUES (1, 'Medis')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO secretary_internal_coordination_attachments (id, coordination_id, file_path) VALUES (1, 1, {coordination_path})")
        .insert().await?;
    laravel::db::query!("INSERT INTO secretary_confidential_letters (id, owner_division) VALUES (1, 'divisi medis')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO secretary_confidential_letter_attachments (id, letter_id, file_path) VALUES (1, 1, {confidential_letter_path})")
        .insert().await?;
    laravel::db::query!("INSERT INTO disciplinary_cases (id, subject_user_id) VALUES (1, 42), (2, 43)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO disciplinary_case_attachments (id, case_id, file_path) VALUES (1, 1, {disciplinary_case_path}), (2, 2, {other_subject_case_path})")
        .insert().await?;
    laravel::db::query!("INSERT INTO disciplinary_warning_letters (id, subject_user_id) VALUES (1, 42), (2, 43)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO disciplinary_warning_letter_attachments (id, warning_letter_id, file_path) VALUES (1, 1, {warning_letter_path}), (2, 2, {other_subject_warning_path})")
        .insert().await?;
    let additional_documents = format!("primary|{additional_user_document_path}");
    laravel::db::query!("INSERT INTO user_rh (id, file_ktp, dokumen_lainnya) VALUES (42, {own_user_document_path}, NULL), (43, {other_user_document_path}, {additional_documents})")
        .insert().await?;
    laravel::db::query!("INSERT INTO medical_records (id, mri_file_path, visibility_scope, created_by) VALUES (1, {standard_medical_path}, 'standard', 43)")
        .insert().await?;
    laravel::db::query!("INSERT INTO medical_records (id, ktp_file_path, visibility_scope, created_by) VALUES (2, {private_own_medical_path}, 'forensic_private', 42)")
        .insert().await?;
    laravel::db::query!("INSERT INTO medical_records (id, visum_letter_file_path, visibility_scope, created_by) VALUES (3, {private_other_medical_path}, 'forensic_private', 43)")
        .insert().await?;
    laravel::db::query!(
        "INSERT INTO medical_records (id, visibility_scope, created_by) VALUES (4, 'forensic_private', 42)"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO medical_record_supporting_images (id, medical_record_id, file_path) VALUES (1, 4, {private_supporting_path})")
        .insert().await?;
    laravel::db::query!("INSERT INTO medical_records (id, ktp_file_path, visibility_scope, created_by) VALUES (5, {private_capability_path}, 'forensic_private', 46)")
        .insert().await?;
    laravel::db::query!(
        "INSERT INTO forensic_private_access_grants (id, medic_user_id, can_view_own) VALUES (1, 42, 1)"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "INSERT INTO forensic_private_access_grants (id, medic_user_id, can_view_all) VALUES (2, 43, 1)"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (id, medic_user_id, can_edit) VALUES (3, 46, 1)")
        .insert()
        .await?;

    let listing_response = app.get("/actions/get_inbox.php").acting_as(&user(42, "Medical")).await;
    assert!(
        listing_response
            .header("cache-control")
            .unwrap_or_default()
            .contains("no-store")
    );
    let listing = listing_response.assert_ok().json();
    assert_eq!(listing["unread"], 4);
    assert_eq!(listing["items"].as_array().unwrap().len(), 8);
    let listed_ids: Vec<i64> = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["item_id"].as_i64().unwrap())
        .collect();
    assert!(listed_ids.contains(&100));
    assert!(listed_ids.contains(&103), "protected disciplinary notice is retained");
    assert!(listed_ids.contains(&201));
    assert!(listed_ids.contains(&202));
    assert!(listed_ids.contains(&207));
    assert!(listed_ids.contains(&301));
    assert!(listed_ids.contains(&302));
    assert!(listed_ids.contains(&307));
    assert!(!listed_ids.contains(&203), "letters for another division stay hidden");
    assert!(!listed_ids.contains(&303), "minutes for another division stay hidden");
    assert!(!listed_ids.contains(&206), "a per-user hidden letter stays hidden");
    assert!(!listed_ids.contains(&306), "per-user hidden minutes stay hidden");
    let personal_item = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["item_id"] == 100)
        .unwrap();
    assert_eq!(personal_item["source_type"], "user_inbox");
    assert_eq!(personal_item["badge"], "SYSTEM");
    let letter_item = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["source_type"] == "incoming_letter" && item["item_id"] == 201)
        .unwrap();
    assert!(
        letter_item["message"]
            .as_str()
            .unwrap()
            .contains("Synthetic &lt;Clinic&gt;")
    );
    assert_eq!(letter_item["is_read"], 1, "shared read state is user-specific");
    let letter_with_attachment = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["source_type"] == "incoming_letter" && item["item_id"] == 202)
        .unwrap();
    assert!(
        letter_with_attachment["message"]
            .as_str()
            .unwrap()
            .contains("/ajax/secure_file.php?path=")
    );

    let encoded_path = url::form_urlencoded::byte_serialize(relative_file_path.as_bytes()).collect::<String>();
    let secure_file_response = app
        .get(format!("/ajax/secure_file.php?path={encoded_path}"))
        .acting_as(&user(42, "Medical"))
        .await;
    let secure_file = secure_file_response.assert_ok();
    assert_eq!(secure_file.text(), "synthetic secure attachment");
    assert_eq!(
        secure_file.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert_eq!(secure_file.header("x-content-type-options"), Some("nosniff"));
    assert!(
        secure_file
            .header("content-disposition")
            .is_some_and(|value| value.starts_with("inline; filename=\"synthetic-inbox-"))
    );
    assert!(
        secure_file
            .header("content-type")
            .is_some_and(|value| value.starts_with("text/plain"))
    );
    app.get(format!("/ajax/secure_file.php?path={encoded_path}"))
        .acting_as(&user(43, "Executive"))
        .await
        .assert_status(403);
    app.get("/ajax/secure_file.php?path=storage%2Fletters%2F..%2F.env")
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(403);
    let encoded_symlink = url::form_urlencoded::byte_serialize(symlink_relative_path.as_bytes()).collect::<String>();
    app.get(format!("/ajax/secure_file.php?path={encoded_symlink}"))
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(403);
    app.get("/ajax/secure_file.php?path=")
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(400);
    app.get("/ajax/secure_file.php?path=not-storage%2Ffile.txt")
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(400);
    let missing_path = format!("storage/letters/missing-{}.txt", std::process::id());
    let encoded_missing = url::form_urlencoded::byte_serialize(missing_path.as_bytes()).collect::<String>();
    app.get(format!("/ajax/secure_file.php?path={encoded_missing}"))
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(404);
    let encoded_unlinked =
        url::form_urlencoded::byte_serialize(unlinked_reimbursement_path.as_bytes()).collect::<String>();
    app.get(format!("/ajax/secure_file.php?path={encoded_unlinked}"))
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(403);

    let encoded_reimbursement = url::form_urlencoded::byte_serialize(reimbursement_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_reimbursement}"))
            .acting_as(&user(42, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic reimbursement"
    );
    let encoded_identity = url::form_urlencoded::byte_serialize(identity_path.as_bytes()).collect::<String>();
    let identity_response = app
        .get(format!("/ajax/secure_file.php?path={encoded_identity}"))
        .acting_as(&user(42, "Medical"))
        .await;
    let identity_response = identity_response.assert_ok();
    assert_eq!(identity_response.text(), "synthetic identity document");
    assert_eq!(identity_response.header("content-type"), Some("text/plain"));
    let encoded_restaurant = url::form_urlencoded::byte_serialize(restaurant_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_restaurant}"))
            .acting_as(&user(42, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic restaurant identity"
    );
    app.get(format!("/ajax/secure_file.php?path={encoded_restaurant}"))
        .acting_as(&user(44, "Medical"))
        .await
        .assert_status(403);
    let mut non_staff = user(44, "Medical");
    non_staff.role = "Manager".to_owned();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_restaurant}"))
            .acting_as(&non_staff)
            .await
            .assert_ok()
            .text(),
        "synthetic restaurant identity"
    );
    let encoded_police_badge = url::form_urlencoded::byte_serialize(police_badge_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_police_badge}"))
            .acting_as(&user(44, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic police badge"
    );
    let encoded_cooperation_input =
        url::form_urlencoded::byte_serialize(cooperation_input_path.as_bytes()).collect::<String>();
    for division in ["General Affair", "Executive", "Secretary"] {
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded_cooperation_input}"))
                .acting_as(&user(44, division))
                .await
                .assert_ok()
                .text(),
            "synthetic cooperation input"
        );
    }
    app.get(format!("/ajax/secure_file.php?path={encoded_cooperation_input}"))
        .acting_as(&user(44, "Medical"))
        .await
        .assert_status(403);
    let encoded_document = url::form_urlencoded::byte_serialize(document_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_document}"))
            .acting_as(&user(42, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic library document"
    );
    let encoded_applicant = url::form_urlencoded::byte_serialize(applicant_path.as_bytes()).collect::<String>();
    app.get(format!("/ajax/secure_file.php?path={encoded_applicant}"))
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(403);
    let mut manager = user(43, "Medical");
    manager.role = "Manager".to_owned();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_applicant}"))
            .acting_as(&manager)
            .await
            .assert_ok()
            .text(),
        "synthetic application"
    );
    let encoded_anniversary = url::form_urlencoded::byte_serialize(anniversary_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_anniversary}"))
            .acting_as(&user(42, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic anniversary"
    );
    app.get("/ajax/secure_file.php?path=storage%2Fwork_anniversary%2F42_26.png")
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(404);

    for (path, expected) in [
        (&outgoing_letter_path, "synthetic outgoing letter"),
        (&minutes_attachment_path, "synthetic minutes attachment"),
    ] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded}"))
                .acting_as(&user(42, "Medical"))
                .await
                .assert_ok()
                .text(),
            expected
        );
        app.get(format!("/ajax/secure_file.php?path={encoded}"))
            .acting_as(&user(43, "Executive"))
            .await
            .assert_status(403);
    }

    for (path, expected) in [
        (&file_record_path, "synthetic secretary file"),
        (&visit_agenda_path, "synthetic visit agenda"),
        (&coordination_path, "synthetic internal coordination"),
        (&confidential_letter_path, "synthetic confidential letter"),
    ] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded}"))
                .acting_as(&user(42, "Medical"))
                .await
                .assert_ok()
                .text(),
            expected
        );
    }
    let out_of_division_path = "storage/secretary/file_records/other-division.txt";
    let encoded_out_of_division =
        url::form_urlencoded::byte_serialize(out_of_division_path.as_bytes()).collect::<String>();
    app.get(format!("/ajax/secure_file.php?path={encoded_out_of_division}"))
        .acting_as(&user(42, "Medical"))
        .await
        .assert_status(403);
    for (path, expected) in [
        (&disciplinary_case_path, "synthetic disciplinary case"),
        (&warning_letter_path, "synthetic warning letter"),
    ] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded}"))
                .acting_as(&user(42, "Medical"))
                .await
                .assert_ok()
                .text(),
            expected
        );
        app.get(format!("/ajax/secure_file.php?path={encoded}"))
            .acting_as(&user(44, "Medical"))
            .await
            .assert_status(403);
    }
    let mut committee = user(99, "Disciplinary Committee");
    committee.role = "Staff".to_owned();
    for (path, expected) in [
        (&other_subject_case_path, "synthetic other subject case"),
        (&other_subject_warning_path, "synthetic other subject warning"),
    ] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded}"))
                .acting_as(&committee)
                .await
                .assert_ok()
                .text(),
            expected
        );
    }
    let encoded_own_user_document =
        url::form_urlencoded::byte_serialize(own_user_document_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_own_user_document}"))
            .acting_as(&user(42, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic own user document"
    );
    for path in [&other_user_document_path, &additional_user_document_path] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        app.get(format!("/ajax/secure_file.php?path={encoded}"))
            .acting_as(&user(42, "Medical"))
            .await
            .assert_status(403);
        let mut manager = user(44, "Medical");
        manager.role = "Manager".to_owned();
        let expected = if path == &other_user_document_path {
            "synthetic other user document"
        } else {
            "synthetic additional user document"
        };
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded}"))
                .acting_as(&manager)
                .await
                .assert_ok()
                .text(),
            expected
        );
    }
    for (path, viewer, expected) in [
        (
            &standard_medical_path,
            user(44, "Medical"),
            "synthetic standard medical record",
        ),
        (
            &private_own_medical_path,
            user(42, "Medical"),
            "synthetic private own medical record",
        ),
        (
            &private_other_medical_path,
            user(43, "Medical"),
            "synthetic private other medical record",
        ),
        (
            &private_other_medical_path,
            user(44, "Forensic"),
            "synthetic private other medical record",
        ),
        (
            &private_supporting_path,
            user(42, "Medical"),
            "synthetic private supporting image",
        ),
    ] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        assert_eq!(
            app.get(format!("/ajax/secure_file.php?path={encoded}"))
                .acting_as(&viewer)
                .await
                .assert_ok()
                .text(),
            expected
        );
    }
    let mut programmer = user(45, "Medical");
    programmer.full_name = "Dr. Programmer Roxwood".to_owned();
    let encoded_private_for_programmer =
        url::form_urlencoded::byte_serialize(private_other_medical_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_private_for_programmer}"))
            .acting_as(&programmer)
            .await
            .assert_ok()
            .text(),
        "synthetic private other medical record"
    );
    for (path, viewer) in [
        (&private_own_medical_path, user(44, "Medical")),
        (&private_other_medical_path, user(42, "Medical")),
    ] {
        let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        app.get(format!("/ajax/secure_file.php?path={encoded}"))
            .acting_as(&viewer)
            .await
            .assert_status(403);
    }
    let encoded_private_capability =
        url::form_urlencoded::byte_serialize(private_capability_path.as_bytes()).collect::<String>();
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_private_capability}"))
            .acting_as(&user(46, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic private capability grant"
    );
    app.get(format!("/ajax/secure_file.php?path={encoded_private_capability}"))
        .acting_as(&user(44, "Medical"))
        .await
        .assert_status(403);

    laravel::db::query!("ALTER TABLE forensic_private_access_grants DROP COLUMN can_view_own, DROP COLUMN can_create, DROP COLUMN can_edit, DROP COLUMN can_delete")
        .update().await?;
    assert_eq!(
        app.get(format!("/ajax/secure_file.php?path={encoded_private_for_programmer}"))
            .acting_as(&user(43, "Medical"))
            .await
            .assert_ok()
            .text(),
        "synthetic private other medical record"
    );
    laravel::db::query!("ALTER TABLE forensic_private_access_grants DROP COLUMN can_view_all")
        .update()
        .await?;
    app.get(format!("/ajax/secure_file.php?path={encoded_private_for_programmer}"))
        .acting_as(&user(43, "Medical"))
        .await
        .assert_status(403);
    let expired_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE id = 102")
        .scalar()
        .await?
        .unwrap_or_default();
    let protected_read: i64 = laravel::db::query!("SELECT is_read FROM user_inbox WHERE id = 103")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(expired_count, 0, "ordinary notifications older than 28 days are purged");
    assert_eq!(protected_read, 1, "notifications older than 14 days become read");
    let old_shared_read: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND is_read = 1 AND ((item_type = 'incoming_letter' AND item_id = 207) OR (item_type = 'meeting_minutes' AND item_id = 307))")
        .scalar().await?.unwrap_or_default();
    assert_eq!(
        old_shared_read, 2,
        "visible shared records older than 14 days become read"
    );

    let read_personal = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("item_id", "100")])
        .await
        .assert_ok()
        .json();
    assert_eq!(read_personal["success"], true);
    let personal_read: i64 = laravel::db::query!("SELECT is_read FROM user_inbox WHERE id = 100 AND user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    let other_personal_read: i64 =
        laravel::db::query!("SELECT is_read FROM user_inbox WHERE id = 101 AND user_id = 43")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(personal_read, 1);
    assert_eq!(other_personal_read, 0);

    let read_letter = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([
            ("_token", "synthetic-csrf-token"),
            ("item_id", "201"),
            ("source_type", "incoming_letter"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(read_letter["success"], true);
    laravel::db::query!("INSERT INTO incoming_letters (id, target_user_id, division_scope) VALUES (204, 43, 'Medis'), (205, 43, 'Executive')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO meeting_minutes (id, division_scope) VALUES (304, 'Medis'), (305, 'Executive')")
        .insert()
        .await?;
    let read_all = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("bulk_action", "mark_all")])
        .await
        .assert_ok()
        .json();
    assert_eq!(read_all["success"], true);
    let visible_read: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND is_read = 1 AND ((item_type = 'incoming_letter' AND item_id IN (201, 202, 204)) OR (item_type = 'meeting_minutes' AND item_id IN (301, 302, 304)))")
        .scalar()
        .await?
        .unwrap_or_default();
    let hidden_state: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND item_id IN (203, 205, 303, 305)"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(visible_read, 6);
    assert_eq!(hidden_state, 0);

    let bulk = app
        .post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("bulk_action", "delete_all")])
        .await
        .assert_ok()
        .json();
    assert_eq!(bulk["success"], true);

    let remaining_inbox: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    let other_user_inbox: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE user_id = 43")
        .scalar()
        .await?
        .unwrap_or_default();
    let visible_state: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND is_deleted = 1")
            .scalar()
            .await?
            .unwrap_or_default();
    let out_of_division_state: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND item_id IN (203, 303)"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(remaining_inbox, 0);
    assert_eq!(other_user_inbox, 1);
    assert_eq!(visible_state, 10);
    assert_eq!(out_of_division_state, 0);

    let deleted = app
        .post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("item_id", "101")])
        .await
        .assert_ok()
        .json();
    assert_eq!(deleted["success"], true);
    let other_user_inbox: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE id = 101 AND user_id = 43")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(other_user_inbox, 1);

    let invalid = app
        .post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([
            ("_token", "synthetic-csrf-token"),
            ("source_type", "unknown"),
            ("item_id", "999"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(invalid["success"], false);

    app.post("/actions/delete_inbox.php")
        .form([("_token", "synthetic-csrf-token"), ("item_id", "100")])
        .await
        .assert_redirect_contains("/login");
    app.post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "invalid-csrf-token"), ("item_id", "100")])
        .await
        .assert_status(419);
    let invalid_read = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([
            ("_token", "synthetic-csrf-token"),
            ("item_id", "201"),
            ("source_type", "unknown"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(invalid_read["success"], false);
    app.post("/actions/read_inbox.php")
        .form([("_token", "synthetic-csrf-token"), ("item_id", "100")])
        .await
        .assert_redirect_contains("/login");
    app.post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "invalid-csrf-token"), ("item_id", "100")])
        .await
        .assert_status(419);
    fs::remove_file(relative_file_path)?;
    fs::remove_file(symlink_relative_path)?;
    fs::remove_file(outside_file_path)?;
    fs::remove_file(reimbursement_path)?;
    fs::remove_file(applicant_path)?;
    fs::remove_file(document_path)?;
    fs::remove_file(anniversary_path)?;
    fs::remove_file(file_record_path)?;
    fs::remove_file(visit_agenda_path)?;
    fs::remove_file(coordination_path)?;
    fs::remove_file(confidential_letter_path)?;
    fs::remove_file(disciplinary_case_path)?;
    fs::remove_file(warning_letter_path)?;
    fs::remove_file(other_subject_case_path)?;
    fs::remove_file(other_subject_warning_path)?;
    fs::remove_file(own_user_document_path)?;
    fs::remove_file(other_user_document_path)?;
    fs::remove_file(additional_user_document_path)?;
    fs::remove_file(standard_medical_path)?;
    fs::remove_file(private_own_medical_path)?;
    fs::remove_file(private_other_medical_path)?;
    fs::remove_file(private_supporting_path)?;
    Ok(())
}

#[laravel::test(app = inbox_test_app)]
async fn inbox_rate_limit_matches_user_and_request_ip_contract(app: Application) -> laravel::Result<()> {
    create_tables().await?;
    for _ in 0..30 {
        app.get("/actions/get_inbox.php")
            .acting_as(&user(7001, "Medical"))
            .await
            .assert_ok();
    }

    let blocked = app
        .get("/actions/get_inbox.php")
        .acting_as(&user(7001, "Medical"))
        .await;
    assert_eq!(blocked.status(), 429);
    assert!(
        blocked
            .header("retry-after")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|seconds| seconds > 0)
    );
    let payload = blocked.json();
    assert_eq!(payload["success"], false);
    assert_eq!(
        payload["message"],
        "Inbox dipanggil terlalu sering. Coba lagi sebentar."
    );
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));

    app.get("/actions/get_inbox.php")
        .acting_as(&user(7002, "Medical"))
        .await
        .assert_ok();
    app.get("/actions/get_inbox.php")
        .acting_as(&user(7001, "Medical"))
        .with_ip([127, 0, 0, 2])
        .await
        .assert_ok();
    Ok(())
}
