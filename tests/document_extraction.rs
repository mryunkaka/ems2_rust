use std::io::{Cursor, Write};

use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

fn office_file(path: &str, xml: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn legacy_word_file() -> Vec<u8> {
    let mut word = vec![0u8; 0x260];
    let ascii = b"Legacy searchable";
    let unicode: Vec<u16> = " teks Ω\r".encode_utf16().collect();
    word[0..2].copy_from_slice(&0xa5ecu16.to_le_bytes());
    word[2..4].copy_from_slice(&0x00c1u16.to_le_bytes());
    word[10..12].copy_from_slice(&0x0200u16.to_le_bytes());
    word[32..34].copy_from_slice(&14u16.to_le_bytes());
    word[62..64].copy_from_slice(&22u16.to_le_bytes());
    word[76..80].copy_from_slice(&((ascii.len() + unicode.len()) as u32).to_le_bytes());
    word[152..154].copy_from_slice(&93u16.to_le_bytes());
    word[0x1a6..0x1aa].copy_from_slice(&33u32.to_le_bytes());
    word[0x200..0x200 + ascii.len()].copy_from_slice(ascii);
    for (i, character) in unicode.iter().enumerate() {
        word[0x240 + i * 2..0x242 + i * 2].copy_from_slice(&character.to_le_bytes());
    }
    let mut clx = vec![2u8];
    clx.extend_from_slice(&28u32.to_le_bytes());
    for cp in [0, ascii.len() as u32, (ascii.len() + unicode.len()) as u32] {
        clx.extend_from_slice(&cp.to_le_bytes());
    }
    for fc in [0x4000_0400u32, 0x240u32] {
        clx.extend_from_slice(&0u16.to_le_bytes());
        clx.extend_from_slice(&fc.to_le_bytes());
        clx.extend_from_slice(&0u16.to_le_bytes());
    }
    let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    compound
        .create_stream("/WordDocument")
        .unwrap()
        .write_all(&word)
        .unwrap();
    compound.create_stream("/1Table").unwrap().write_all(&clx).unwrap();
    compound.into_inner().into_inner()
}

fn pdf_file() -> Vec<u8> {
    use lopdf::{
        Document, Object, Stream,
        content::{Content, Operation},
        dictionary,
    };
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let font = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier"});
    let resources = doc.add_object(dictionary! {"Font" => dictionary! {"F1" => font}});
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Tj", vec![Object::string_literal("PDF searchable phrase")]),
            Operation::new("ET", vec![]),
        ],
    };
    let contents = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page = doc.add_object(dictionary! {"Type" => "Page", "Parent" => pages, "Contents" => contents});
    doc.objects.insert(
        pages,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1, "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()]
        }),
    );
    let catalog = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages});
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

#[laravel::test]
async fn uploaded_office_and_pdf_documents_are_searchable_and_can_be_reindexed(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Extraction QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Lead Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medical Affair','Extraction QA')"
    )
    .statement()
    .await?;
    let folder = db::query!("SELECT id FROM document_folders WHERE name='Extraction QA'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?
        .to_string();
    let files = [
        ("qa.doc", legacy_word_file(), "Legacy searchable teks Ω"),
        (
            "qa.docx",
            office_file(
                "word/document.xml",
                "<w:document xmlns:w=\"urn:w\"><w:p><w:r><w:t>Word &amp; searchable</w:t></w:r></w:p></w:document>",
            ),
            "Word & searchable",
        ),
        (
            "qa.xlsx",
            office_file(
                "xl/worksheets/sheet1.xml",
                "<worksheet><c><v>123456</v></c></worksheet>",
            ),
            "123456",
        ),
        (
            "qa.odt",
            office_file("content.xml", "<office><p>Open document phrase</p></office>"),
            "Open document phrase",
        ),
        ("qa.pdf", pdf_file(), "PDF searchable phrase"),
        (
            "qa.xls",
            include_bytes!("fixtures/consumer-import-active.xls").to_vec(),
            "QA111111",
        ),
    ];
    for (name, bytes, phrase) in files {
        app.post("/dashboard/document-management")
            .acting_as(&user)
            .attach("document", Attachment::from_data(bytes, name))
            .form([("folder_id", folder.as_str()), ("title", name), ("tags", "qa")])
            .await
            .assert_redirect();
        let row = db::query!("SELECT id,extracted_text,extraction_status FROM document_files WHERE title={name}")
            .select_one()
            .await?
            .or_abort(500)?;
        assert_eq!(row.try_get::<String>("extraction_status")?, "done");
        assert!(row.try_get::<String>("extracted_text")?.contains(phrase));
        let id: i32 = row.try_get("id")?;
        db::query!("UPDATE document_files SET extracted_text=NULL,extraction_status='unsupported' WHERE id={id}")
            .statement()
            .await?;
        app.post(&format!("/dashboard/document-management/{id}/extract"))
            .acting_as(&user)
            .await
            .assert_redirect();
        let updated = db::query!("SELECT extracted_text FROM document_files WHERE id={id}")
            .select_one()
            .await?
            .or_abort(500)?;
        assert!(updated.try_get::<String>("extracted_text")?.contains(phrase));
    }
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("QA Sheet").unwrap();
    sheet.write_string(0, 0, "Judul").unwrap();
    sheet.write_string(0, 1, "Nilai").unwrap();
    sheet.write_string(1, 0, "Contoh").unwrap();
    sheet.write_number(1, 1, 42.0).unwrap();
    let bytes = workbook.save_to_buffer().unwrap();
    app.post("/dashboard/document-management")
        .acting_as(&user)
        .attach("document", Attachment::from_data(bytes, "preview.xlsx"))
        .form([("folder_id", folder.as_str()), ("title", "Preview QA")])
        .await
        .assert_redirect();
    let preview_id = db::query!("SELECT id FROM document_files WHERE title='Preview QA'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
    app.get(&format!("/dashboard/documents/{preview_id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("detail.sheets.0.name", "QA Sheet")
        .equals("detail.sheets.0.rows.0.0", "Judul")
        .equals("detail.sheets.0.rows.0.1", "Nilai")
        .equals("detail.sheets.0.rows.1.0", "Contoh")
        .equals("detail.sheets.0.rows.1.1", "42")
        .equals("detail.sheets.0.truncated", false);
    app.get(&format!("/dashboard/documents/{preview_id}"))
        .await
        .assert_redirect();
    app.post("/dashboard/document-management")
        .acting_as(&user)
        .attach(
            "document",
            Attachment::from_data(b"%PDF-1.4\n%%EOF".to_vec(), "scan.pdf"),
        )
        .form([("folder_id", folder.as_str()), ("title", "Scanned QA")])
        .await
        .assert_redirect();
    let scan = db::query!("SELECT id,extraction_status FROM document_files WHERE title='Scanned QA'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i32 = scan.try_get("id")?;
    assert_eq!(scan.try_get::<String>("extraction_status")?, "failed");
    app.post(&format!("/dashboard/document-management/{id}/update"))
        .acting_as(&user)
        .json(json!({"title":"Scanned QA"}))
        .await
        .assert_status(422);
    app.post(&format!("/dashboard/document-management/{id}/update"))
        .acting_as(&user)
        .json(json!({"title":"Scanned QA","manual_content":"Teks scan QA"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "document_files",
        json!({"id":id,"extraction_status":"manual","extracted_text":"Teks scan QA"}),
    )
    .await;
    app.post("/dashboard/document-management")
        .acting_as(&user)
        .attach(
            "document",
            Attachment::from_data(b"Original searchable text".to_vec(), "original.txt"),
        )
        .form([
            ("folder_id", folder.as_str()),
            ("title", "Original QA"),
            ("manual_content", "Manual fallback"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "document_files",
        json!({"title":"Original QA","extraction_status":"done","extracted_text":"Original searchable text"}),
    )
    .await;
    Ok(())
}
