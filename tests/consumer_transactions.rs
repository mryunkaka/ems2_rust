use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn manual_and_excel_transactions_are_scoped_and_deduplicated(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Pharmacy Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let manager_id = manager.id as i64;
    db::query!("UPDATE user_rh SET division = 'Executive' WHERE id = {manager_id}")
        .statement()
        .await?;
    let medic = create!(UserRh {
        full_name: "QA Pharmacy Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let medic_id = medic.id as i32;
    db::query!("UPDATE user_rh SET position = 'paramedic' WHERE id = {medic_id}")
        .statement()
        .await?;
    let package = db::query!("INSERT INTO packages (name, price, bandage_qty, unit_code) VALUES ('PAKET A QA', 100, 2, 'roxwood') RETURNING id")
        .select_one().await?.unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!("INSERT INTO packages (name,price,bandage_qty,ifaks_qty,painkiller_qty,unit_code) VALUES ('EMPTY QA',0,0,0,0,'roxwood')")
        .statement().await?;
    let medic_id = medic_id.to_string();
    let package_id = package_id.to_string();
    let page = app.get("/dashboard/consumers?unit=roxwood").acting_as(&manager).await;
    page.assert_ok().assert_inertia().has("manual_farmasi_token");
    let key = format!("manual_farmasi_token_{manager_id}_roxwood");
    let mut token = String::new();
    page.assert_session_where::<String>(&key, |value| {
        token = value;
        true
    });
    assert_eq!(token.len(), 64);
    let form = [
        ("manual_farmasi_token", token.as_str()),
        ("unit", "roxwood"),
        ("transaction_date", "2026-09-06"),
        ("consumer_name", "qa-12.34/56"),
        ("medic_id", medic_id.as_str()),
        ("package_mode", "bundle"),
        ("package_id", package_id.as_str()),
    ];
    app.post("/dashboard/consumers/manual")
        .acting_as(&medic)
        .form(form)
        .await
        .assert_status(403);
    app.get("/dashboard/consumers/import-template?unit=roxwood")
        .acting_as(&medic)
        .await
        .assert_status(403);
    let first = app.post("/dashboard/consumers/manual?search=QA%2B12&range=custom&from=2026-09-01&to=2026-09-10&submitted=1&unit=alta")
        .acting_as(&manager)
        .with_cookies_from(&page)
        .form(form)
        .await;
    first.assert_redirect_to(
        "/dashboard/consumers?unit=roxwood&search=QA%2B12&range=custom&from=2026-09-01&to=2026-09-10&submitted=1",
    );
    app.assert_database_has("sales", json!({"consumer_name":"QA123456"}))
        .await;
    db::query!("UPDATE sales SET consumer_name='qa-12.34/56' WHERE consumer_name='QA123456'")
        .statement()
        .await?;
    app.post("/dashboard/consumers/manual")
        .from("/dashboard/consumers")
        .acting_as(&manager)
        .with_cookies_from(&first)
        .form(form)
        .await
        .assert_redirect_back_with_errors(&["manual_farmasi_token"]);
    app.post("/dashboard/consumers/manual")
        .from("/dashboard/consumers")
        .acting_as(&manager)
        .with_session(json!({(key):token}))
        .form(form)
        .await
        .assert_redirect_back_with_errors(&["consumer_name"]);
    db::query!("UPDATE sales SET consumer_name='QA123456' WHERE consumer_name='qa-12.34/56'")
        .statement()
        .await?;
    app.post("/dashboard/consumers/manual")
        .acting_as(&manager)
        .form([
            ("unit", "alta"),
            ("transaction_date", "2026-09-06"),
            ("consumer_name", "QA123456"),
            ("medic_id", medic_id.as_str()),
            ("package_mode", "bundle"),
            ("package_id", package_id.as_str()),
        ])
        .await
        .assert_status(403);
    app.get("/dashboard/consumers/import-template?unit=roxwood")
        .acting_as(&manager)
        .await
        .assert_ok();
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Data Import").unwrap();
    for (row, values) in [
        [
            "Consumer Identifier / Legacy Consumer Name",
            "Package Name",
            "Citizen ID (Optional)",
            "Tanggal Transaksi",
        ],
        ["QA123456", "PAKET A QA", "QA123456", "2026-09-06"],
        ["QA654321", "PAKET A QA", "QA654321", "06/09/2026"],
        ["QA999999", "Missing package", "QA999999", "2026-09-06"],
        ["QA888888", "EMPTY QA", "QA888888", "06-09-2026"],
    ]
    .iter()
    .enumerate()
    {
        for (col, value) in values.iter().enumerate() {
            sheet.write_string(row as u32, col as u16, *value).unwrap();
        }
    }
    let bytes = workbook.save_to_buffer().unwrap();
    app.post("/dashboard/consumers/import")
        .acting_as(&manager)
        .form([("unit", "roxwood"), ("medic_id", medic_id.as_str())])
        .attach("excel_file", Attachment::from_data(bytes, "import.xlsx"))
        .follow_redirects()
        .await
        .assert_ok()
        .assert_see("Baris 4: paket tidak ditemukan.")
        .assert_see("Baris 5: paket tidak ditemukan.");
    app.assert_database_has(
        "sales",
        json!({"consumer_name": "QA654321", "price": 100, "qty_bandage": 2}),
    )
    .await;
    let count = db::query!(
        "SELECT COUNT(*)::bigint AS count FROM sales WHERE consumer_name IN ('QA123456', 'QA654321', 'QA999999')"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("count")?;
    assert_eq!(count, 2);

    app.post("/dashboard/consumers/import")
        .acting_as(&manager)
        .form([("unit", "roxwood"), ("medic_id", medic_id.as_str())])
        .attach(
            "excel_file",
            Attachment::from_data(
                include_bytes!("fixtures/consumer-import-active.xls").to_vec(),
                "import.xls",
            ),
        )
        .follow_redirects()
        .await
        .assert_ok();
    app.assert_database_has(
        "sales",
        json!({"consumer_name": "QA111111", "price": 100, "qty_bandage": 2}),
    )
    .await;
    app.assert_database_has(
        "sales",
        json!({"consumer_name": "QA222222", "price": 100, "qty_bandage": 2}),
    )
    .await;

    db::query!("ALTER TABLE sales ADD CONSTRAINT qa_import_failure CHECK (consumer_name <> 'QAROLLBACK2')")
        .statement()
        .await?;
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Data Import").unwrap();
    for (row, values) in [
        [
            "Consumer Identifier / Legacy Consumer Name",
            "Package Name",
            "Citizen ID (Optional)",
            "Tanggal Transaksi",
        ],
        ["QAROLLBACK1", "PAKET A QA", "QAROLLBACK1", "2026-09-07"],
        ["QAROLLBACK2", "PAKET A QA", "QAROLLBACK2", "2026-09-07"],
    ]
    .iter()
    .enumerate()
    {
        for (col, value) in values.iter().enumerate() {
            sheet.write_string(row as u32, col as u16, *value).unwrap();
        }
    }
    app.post("/dashboard/consumers/import")
        .acting_as(&manager)
        .form([("unit", "roxwood"), ("medic_id", medic_id.as_str())])
        .attach(
            "excel_file",
            Attachment::from_data(workbook.save_to_buffer().unwrap(), "rollback.xlsx"),
        )
        .await
        .assert_status(500);
    let count = db::query!("SELECT count(*) AS n FROM sales WHERE consumer_name IN ('QAROLLBACK1','QAROLLBACK2')")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("n")?;
    assert_eq!(count, 0);
    Ok(())
}

#[laravel::test]
async fn legacy_consumer_import_uses_unit_permissions_and_returns_row_results(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Import Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "QA Import Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let medic_id = medic.id as i32;
    db::query!("UPDATE user_rh SET position = 'paramedic' WHERE id = {medic_id}")
        .statement()
        .await?;
    db::query!("INSERT INTO packages (name,price,bandage_qty,unit_code) VALUES ('QA IMPORT PACK',100,2,'roxwood')")
        .statement()
        .await?;

    app.get("/actions/download_import_sales_template.php")
        .await
        .assert_redirect();
    app.get("/actions/download_import_sales_template.php")
        .acting_as(&medic)
        .await
        .assert_status(403);
    app.get("/actions/download_import_sales_template.php")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.post("/actions/import_sales_excel.php")
        .acting_as(&medic)
        .form([("medic_name", "QA Import Medic")])
        .await
        .assert_status(403);
    app.post("/actions/import_sales_excel.php")
        .acting_as(&manager)
        .form([("medic_name", "Unknown")])
        .await
        .assert_json_path("success", false);

    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    for (row, values) in [
        [
            "Consumer Identifier / Legacy Consumer Name",
            "Package Name",
            "Citizen ID (Optional)",
            "Tanggal Transaksi",
        ],
        ["QALEGACY123", "QA IMPORT PACK", "QALEGACY123", "2026-09-06"],
        ["QALEGACY456", "Missing pack", "QALEGACY456", "2026-09-06"],
    ]
    .iter()
    .enumerate()
    {
        for (col, value) in values.iter().enumerate() {
            sheet.write_string(row as u32, col as u16, *value).unwrap();
        }
    }
    let bytes = workbook.save_to_buffer().unwrap();
    app.post("/actions/import_sales_excel.php")
        .acting_as(&manager)
        .form([("medic_name", "QA Import Medic"), ("medic_position", "executive")])
        .attach("excel_file", Attachment::from_data(bytes, "import.xlsx"))
        .await
        .assert_json_path("success", true)
        .assert_json_path("imported", 1)
        .assert_json_path("skipped", 1);
    app.assert_database_has("sales", json!({
        "consumer_name": "QALEGACY123", "medic_user_id": medic_id, "medic_jabatan": "paramedic", "unit_code": "roxwood"
    })).await;
    Ok(())
}

#[laravel::test]
async fn legacy_manual_consumer_records_bundle_and_custom_with_unit_checks(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Manual Executive",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let actor_id = actor.id as i64;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={actor_id}")
        .statement()
        .await?;
    let medic = create!(UserRh {
        full_name: "Manual Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let medic_id = medic.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic_id}")
        .statement()
        .await?;
    let packages = db::query!(
        r#"INSERT INTO packages
        (name,price,bandage_qty,ifaks_qty,painkiller_qty,unit_code)
        VALUES ('PAKET A MANUAL',100,2,1,0,'roxwood'),
               ('BANDAGE MANUAL',20,2,0,0,'roxwood'),
               ('IFAKS MANUAL',30,0,1,0,'roxwood') RETURNING id"#
    )
    .select()
    .await?;
    let ids: Vec<i32> = packages.iter().map(|r| r.try_get("id")).collect::<Result<_, _>>()?;
    let medic_id = medic_id.to_string();
    let bundle = ids[0].to_string();
    let bandage = ids[1].to_string();
    let ifaks = ids[2].to_string();
    let unnamed = db::query!("INSERT INTO packages (name,price,bandage_qty,ifaks_qty,painkiller_qty,unit_code) VALUES ('Stok Perban QA',42,3,0,0,'roxwood'),('Campuran QA',50,2,1,0,'roxwood') RETURNING id")
        .select().await?;
    let perban: i32 = unnamed[0].try_get("id")?;
    let mixed: i32 = unnamed[1].try_get("id")?;
    let session = json!({(format!("manual_farmasi_token_{actor_id}_roxwood")):"qa-token"});
    let custom = json!({"manual_farmasi_token":"qa-token","unit":"roxwood","transaction_date":"2026-09-11","consumer_name":"QACATEGORY01",
        "medic_id":medic_id.parse::<i32>().unwrap(),"package_mode":"custom","bandage_id":perban});
    app.post("/dashboard/consumers/manual")
        .acting_as(&actor)
        .with_session(session.clone())
        .json(custom)
        .await
        .assert_redirect_to("/dashboard/consumers?unit=roxwood");
    app.assert_database_has(
        "sales",
        json!({"consumer_name":"QACATEGORY01","price":42,"qty_bandage":3}),
    )
    .await;
    app.post("/dashboard/consumers/manual")
        .from("/dashboard/consumers")
        .acting_as(&actor)
        .with_session(session.clone())
        .json(
            json!({"manual_farmasi_token":"qa-token","unit":"roxwood","transaction_date":"2026-09-11","consumer_name":"QACATEGORY02",
            "medic_id":medic_id.parse::<i32>().unwrap(),"package_mode":"custom","bandage_id":mixed}),
        )
        .await
        .assert_status(422);
    let path = "/dashboard/konsumen.php";
    let form = [
        ("action", "add_manual_farmasi"),
        ("manual_farmasi_token", "qa-token"),
        ("transaction_date", "2026-09-10"),
        ("consumer_name", "QAMANUAL01"),
        ("manual_medic_user_id", medic_id.as_str()),
        ("manual_medic_name", "Manual Medic"),
        ("package_main", bundle.as_str()),
    ];
    app.post(path).acting_as(&medic).form(form).await.assert_status(403);
    app.post(path)
        .acting_as(&actor)
        .with_session(session.clone())
        .form(form)
        .await
        .assert_redirect_to("/dashboard/consumers?unit=roxwood");
    app.post(path)
        .from("/dashboard/consumers")
        .acting_as(&actor)
        .with_session(session.clone())
        .form(form)
        .await
        .assert_redirect_back_with_errors(&["consumer_name"]);
    app.post(path)
        .acting_as(&actor)
        .with_session(session.clone())
        .form([
            ("action", "add_manual_farmasi"),
            ("manual_farmasi_token", "qa-token"),
            ("transaction_date", "2026-09-10"),
            ("consumer_name", "QAMANUAL02"),
            ("manual_medic_user_id", medic_id.as_str()),
            ("manual_medic_name", "Manual Medic"),
            ("package_main", "custom"),
            ("package_bandage", bandage.as_str()),
            ("package_ifaks", ifaks.as_str()),
            ("package_painkiller", ""),
        ])
        .await
        .assert_redirect_to("/dashboard/consumers?unit=roxwood");
    app.assert_database_has(
        "sales",
        json!({"consumer_name":"QAMANUAL02","package_name":"Paket Custom",
        "price":50,"qty_bandage":2,"qty_ifaks":1,"unit_code":"roxwood"}),
    )
    .await;
    app.post(path)
        .from("/dashboard/consumers")
        .acting_as(&actor)
        .with_session(session.clone())
        .form([
            ("action", "add_manual_farmasi"),
            ("manual_farmasi_token", "qa-token"),
            ("transaction_date", "2026-09-10"),
            ("consumer_name", "QAMANUAL03"),
            ("manual_medic_user_id", medic_id.as_str()),
            ("manual_medic_name", "Incorrect Name"),
            ("package_main", bundle.as_str()),
        ])
        .await
        .assert_redirect_back_with_errors(&["manual_medic_name"]);
    Ok(())
}

#[laravel::test]
async fn legacy_consumer_entry_uses_selected_unit_and_rejects_other_unit_medic(
    app: Application,
) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Consumer Entry Session QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Consumer Alta Medic QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let actor_id = actor.id as i64;
    let medic_id = medic.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units=1,division='Executive' WHERE id={actor_id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic_id}")
        .statement()
        .await?;
    let package_id = db::query!("INSERT INTO packages (name,price,bandage_qty,ifaks_qty,painkiller_qty,unit_code) VALUES ('PAKET A SESSION',100,2,1,0,'alta') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Consumer Entry Session QA","pin":"1234"}))
        .await;
    let selected = app
        .get("/dashboard/consumers?unit=alta")
        .with_cookies_from(&login)
        .await;
    selected.assert_ok();
    let mut token = String::new();
    selected.assert_session_where::<String>(&format!("manual_farmasi_token_{actor_id}_alta"), |value| {
        token = value;
        true
    });
    let form = json!({"manual_farmasi_token":token,"action":"add_manual_farmasi","transaction_date":"2026-09-10",
        "consumer_name":"SESSIONCONSUMER1","manual_medic_user_id":medic_id,
        "manual_medic_name":"Consumer Alta Medic QA","package_main":package_id.to_string()});
    app.post("/dashboard/konsumen.php")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(form.clone())
        .await
        .assert_redirect_to("/dashboard/consumers?unit=alta");
    app.assert_database_has("sales", json!({"consumer_name":"SESSIONCONSUMER1","unit_code":"alta"}))
        .await;
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={actor_id}")
        .statement()
        .await?;
    app.post("/dashboard/konsumen.php")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(form)
        .await
        .assert_status(422);
    Ok(())
}
