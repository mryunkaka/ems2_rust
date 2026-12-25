use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::prelude::OrAbort;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn public_letter_photos_are_decoded_and_resized(app: Application) -> laravel::Result<()> {
    use image::{DynamicImage, ImageFormat, RgbImage};
    use std::io::Cursor;

    let director = create!(UserRh {
        full_name: "QA Photo Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let target = director.id.to_string();
    let fields = [
        ("institution_name", "QA Photo"),
        ("sender_name", "QA Photo Sender"),
        ("sender_phone", "12345"),
        ("target_user_id", target.as_str()),
        ("appointment_date", "2026-12-17"),
        ("appointment_time", "10:30"),
        ("meeting_topic", "QA photo"),
        ("attachment_content", "QA letter text"),
    ];
    app.post("/public/letter-request")
        .attach(
            "attachments[]",
            Attachment::from_data(b"\x89PNG\r\n\x1a\ninvalid".to_vec(), "invalid.png"),
        )
        .form(fields)
        .await
        .assert_invalid(&["attachments"]);
    let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(1800, 900, image::Rgb([20, 40, 60])));
    let mut data = Cursor::new(Vec::new());
    image.write_to(&mut data, ImageFormat::Png).expect("encode test image");
    app.post("/public/letter-request")
        .attach("attachments[]", Attachment::from_data(data.into_inner(), "photo.png"))
        .form(fields)
        .await
        .assert_redirect();
    let row = db::query!("SELECT a.file_path FROM incoming_letter_attachments a JOIN incoming_letters l ON l.id=a.incoming_letter_id WHERE l.sender_name='QA Photo Sender'")
        .select_one().await?.or_abort(500)?;
    let path: String = row.try_get("file_path")?;
    let disk = storage::disk("local")?;
    let stored = disk.get(&path).await?;
    let decoded = image::load_from_memory(&stored).expect("decode stored image");
    assert_eq!((decoded.width(), decoded.height()), (1200, 600));
    disk.delete(&path).await?;
    Ok(())
}

#[laravel::test]
async fn public_letter_attachment_respects_source_size_limit(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "QA Attachment Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let target = director.id.to_string();
    let fields = [
        ("institution_name", "QA Size"),
        ("sender_name", "QA Size Sender"),
        ("sender_phone", "12345"),
        ("target_user_id", target.as_str()),
        ("appointment_date", "2026-12-17"),
        ("appointment_time", "10:30"),
        ("meeting_topic", "QA size"),
    ];
    app.post("/public/letter-request")
        .attach(
            "attachments[]",
            Attachment::from_data(vec![b'x'; 1024 * 1024 + 1], "large.txt"),
        )
        .form(fields)
        .await
        .assert_invalid(&["attachments"]);
    app.post("/public/letter-request")
        .attach(
            "attachments[]",
            Attachment::from_data(vec![b'x'; 1024 * 1024], "limit.txt"),
        )
        .form(fields)
        .await
        .assert_redirect();
    let row = db::query!("SELECT a.file_path FROM incoming_letter_attachments a JOIN incoming_letters l ON l.id=a.incoming_letter_id WHERE l.sender_name='QA Size Sender'")
        .select_one().await?.or_abort(500)?;
    let path: String = row.try_get("file_path")?;
    storage::disk("local")?.delete(&path).await?;
    Ok(())
}

#[laravel::test]
async fn public_letter_code_preview_does_not_reserve_a_number(app: Application) -> laravel::Result<()> {
    let preview = "/public/letter-request/code?institution_name=Roxwood%20Hospital";
    let response = app.get(preview).await;
    response.assert_ok();
    let code = response.json()["code"].as_str().expect("preview code").to_owned();
    assert!(code.contains("/SM-RH/RH/"));
    app.get(preview).await.assert_json(json!({ "code": code }));
    Ok(())
}

#[laravel::test]
async fn automatic_public_letter_codes_are_unique_at_submission(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Letter Code QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let preview = app
        .get("/public/letter-request/code?institution_name=QA%20Institution")
        .await;
    let preview_code = preview.json()["code"].as_str().expect("preview code").to_owned();
    let input = json!({
        "institution_name":"QA Institution", "letter_code":"",
        "sender_name":"QA Sender", "sender_phone":"12345", "target_user_id":director.id,
        "appointment_date":"2026-12-17", "appointment_time":"10:30", "meeting_topic":"QA meeting"
    });
    for _ in 0..2 {
        app.post("/public/letter-request")
            .json(input.clone())
            .await
            .assert_redirect();
    }
    let rows =
        db::query!("SELECT letter_code FROM incoming_letters WHERE institution_name='QA Institution' ORDER BY id")
            .select()
            .await?;
    assert_eq!(rows.len(), 2);
    let first: String = rows[0].try_get("letter_code")?;
    let second: String = rows[1].try_get("letter_code")?;
    assert_ne!(first, second);
    let mut duplicate = input;
    duplicate["letter_code"] = json!(first);
    app.post("/public/letter-request")
        .json(duplicate)
        .await
        .assert_status(422);
    assert!(!preview_code.is_empty());
    Ok(())
}

#[laravel::test]
async fn public_letter_request_validates_recipient_and_generates_code(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Public Letter QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Public Letter QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/public/letter-request")
        .await
        .assert_ok()
        .assert_inertia()
        .component("PublicLetterRequest");
    let input = json!({
        "institution_name":"Roxwood Hospital", "letter_code":"",
        "sender_name":"QA Sender", "sender_phone":"12345", "target_user_id":staff.id,
        "appointment_date":"2026-12-17", "appointment_time":"10:30",
        "meeting_topic":"QA meeting", "notes":"QA notes"
    });
    app.post("/public/letter-request")
        .json(input.clone())
        .await
        .assert_status(422);
    let found = db::query!("SELECT id FROM incoming_letters WHERE sender_name='QA Sender'")
        .select_one()
        .await?;
    assert!(found.is_none());
    let mut valid = input;
    valid["target_user_id"] = json!(director.id);
    app.post("/public/letter-request").json(valid).await.assert_redirect();
    let row =
        db::query!("SELECT letter_code,division_scope,status FROM incoming_letters WHERE sender_name='QA Sender'")
            .select_one()
            .await?
            .expect("letter saved");
    assert!(row.try_get::<String>("letter_code")?.contains("/SM-RH/"));
    assert_eq!(row.try_get::<String>("division_scope")?, "Executive");
    assert_eq!(row.try_get::<String>("status")?, "unread");
    let target = director.id.to_string();
    app.post("/actions/submit_surat_instansi.php")
        .attach(
            "attachments[]",
            Attachment::from_data(b"Surat QA terlampir".to_vec(), "qa.txt"),
        )
        .form([
            ("institution_name", "QA Instansi"),
            ("sender_name", "QA Multipart"),
            ("sender_phone", "12345"),
            ("target_user_id", target.as_str()),
            ("appointment_date", "2026-12-18"),
            ("appointment_time", "09:15"),
            ("meeting_topic", "QA attachment"),
        ])
        .await
        .assert_redirect();
    let legacy =
        db::query!("SELECT created_ip,target_role_snapshot FROM incoming_letters WHERE sender_name='QA Multipart'")
            .select_one()
            .await?
            .or_abort(500)?;
    assert!(legacy.try_get::<Option<String>>("created_ip")?.is_some());
    assert_eq!(legacy.try_get::<String>("target_role_snapshot")?, "Director");
    let attachment = db::query!("SELECT a.extracted_text,a.extraction_status,a.file_path FROM incoming_letter_attachments a JOIN incoming_letters l ON l.id=a.incoming_letter_id WHERE l.sender_name='QA Multipart'")
        .select_one().await?.or_abort(500)?;
    assert_eq!(attachment.try_get::<String>("extraction_status")?, "done");
    assert_eq!(attachment.try_get::<String>("extracted_text")?, "Surat QA terlampir");
    let path: String = attachment.try_get("file_path")?;
    storage::disk("local")?.delete(&path).await?;
    Ok(())
}
