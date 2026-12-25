use app::models::UserRh;
use laravel::db;
use laravel::http::client;
mod support;

use laravel::testing::prelude::*;
use support::create;

static PULL_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[laravel::test]
async fn older_or_undated_medical_center_records_do_not_replace_newer_records(app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let response = |updated: serde_json::Value, diagnosis: &str| {
        json!({
            "data":[{"id":777,"hospital":"roxwood","nama_pasien":"QA Patient",
                "tanggal_waktu":"2026-12-17 10:00:00","updated_at":updated,"diagnosa":diagnosis}],
            "meta":{"current_page":1,"last_page":1,"total":1}
        })
    };
    let http = client::fake().with(
        "medical-center.test/*",
        client::sequence()
            .push(response(json!("2026-12-18 10:00:00"), "New diagnosis"))
            .push(response(json!("2026-12-17 10:00:00"), "Old diagnosis"))
            .push(response(serde_json::Value::Null, "Undated diagnosis"))
            .push(response(json!("2026-12-19 10:00:00"), "Latest diagnosis")),
    );
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    for _ in 0..2 {
        assert_eq!(
            app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
            "needs_review"
        );
        app.assert_database_has(
            "medical_records",
            json!({
                "source_provider":"medical_center","remote_record_id":"777","remote_diagnosis":"New diagnosis"
            }),
        )
        .await;
        let cache = db::query!(
            "SELECT record_payload_json FROM medical_record_integrations
            WHERE provider='medical_center' AND hospital_code='roxwood' AND remote_record_id='777'"
        )
        .select_one()
        .await?
        .unwrap();
        let payload: serde_json::Value =
            serde_json::from_str(&cache.try_get::<String>("record_payload_json")?).unwrap();
        assert_eq!(payload["diagnosa"], "New diagnosis");
    }
    let older = json!({"id":777,"hospital":"roxwood","nama_pasien":"QA Patient",
        "tanggal_waktu":"2026-12-17 10:00:00","diagnosa":"Old diagnosis"});
    assert!(
        !app::actions::medical_center::sync_mirror(&older, "roxwood", Some("2026-12-17 10:00:00"), None, None, false)
            .await?
    );
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    app.assert_database_has(
        "medical_records",
        json!({
            "source_provider":"medical_center","remote_record_id":"777","remote_diagnosis":"Latest diagnosis"
        }),
    )
    .await;
    http.assert_sent_count(4);
    Ok(())
}

#[laravel::test]
async fn medical_center_monitor_uses_latest_run_id(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Monitor Time QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO medical_record_api_sync_runs (provider,hospital_code,status,started_at,finished_at) VALUES
        ('medical_center','roxwood','synced','2026-12-01','2026-12-05'),
        ('medical_center','roxwood','failed','2026-12-01','2026-12-02')"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-center-monitoring")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("latest.status", "failed")
        .equals("counts.failed", 1);
    Ok(())
}

#[laravel::test]
async fn medical_center_distinct_source_ids_preserve_similar_records(app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let http = client::fake().with("medical-center.test/*", json!({"data":[
        {"id":901,"hospital":"roxwood","nama_pasien":"QA Similar","tanggal_waktu":"2026-12-17 10:00:00","jenis_operasi":"Minor","tindakan_operasi":"QA Procedure"},
        {"id":902,"hospital":"roxwood","nama_pasien":"QA Similar","tanggal_waktu":"2026-12-17 10:00:00","jenis_operasi":"Minor","tindakan_operasi":"QA Procedure"}
    ],"meta":{"current_page":1,"last_page":1,"total":2}}));
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    let local_time = db::query!(
        "SELECT abs(extract(epoch FROM (started_at - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')))) < 60
        AND abs(extract(epoch FROM (finished_at - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')))) < 60 AS valid
        FROM medical_record_api_sync_runs WHERE provider='medical_center' AND hospital_code='roxwood'
        ORDER BY id DESC LIMIT 1"
    )
    .select_one()
    .await?
    .unwrap();
    assert!(local_time.try_get::<bool>("valid")?);
    for id in ["901", "902"] {
        app.assert_database_has(
            "medical_records",
            json!({"source_provider":"medical_center","remote_record_id":id}),
        )
        .await;
    }
    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn medical_center_incomplete_pages_do_not_write_partial_records(app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let http = client::fake().with(
        "medical-center.test/*",
        client::sequence()
            .push(
                json!({"data":[{"id":801,"hospital":"roxwood","nama_pasien":"QA Partial",
                "tanggal_waktu":"2026-12-17 10:00:00"}],"meta":{"current_page":1,"last_page":2,"total":2}}),
            )
            .push(503)
            .push(503)
            .push(503)
            .push(503),
    );
    let status = app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?;
    assert_eq!(status, "failed");
    app.assert_database_missing("medical_record_integrations", json!({"remote_record_id":"801"}))
        .await;
    app.assert_database_missing("medical_records", json!({"remote_record_id":"801"}))
        .await;
    http.assert_sent_count(5);
    Ok(())
}

#[laravel::test]
async fn medical_center_retries_transient_failures(app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let http = client::fake().with(
        "medical-center.test/*",
        client::sequence().push(503).push(json!({"data":[{
            "id":802,"hospital":"roxwood","nama_pasien":"QA Retry","tanggal_waktu":"2026-12-17 10:00:00"
        }],"meta":{"current_page":1,"last_page":1,"total":1}})),
    );
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    app.assert_database_has("medical_record_integrations", json!({"remote_record_id":"802"}))
        .await;
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn medical_center_cache_import_preserves_existing_records(app: Application) -> laravel::Result<()> {
    use app::http::handlers::medical_center_monitor::{CachedRecord, import_cached_records};

    let records = || -> Vec<CachedRecord> {
        serde_json::from_value(json!([{
            "payload":{"id":"cache-qa-1","hospital":"roxwood","nama_pasien":"QA Cache Patient",
                       "tanggal_waktu":"2026-12-17 10:00:00"},
            "record_code":"MR-CACHE-QA-1","patient_name":"QA Cache Patient",
            "event":"2026-12-17 10:00:00","created":null,"updated":null
        }]))
        .unwrap()
    };
    assert_eq!(import_cached_records(records(), false, true).await?, (1, 0, 0, 0));
    assert_eq!(import_cached_records(records(), true, true).await?, (1, 1, 0, 0));
    app.assert_database_has(
        "medical_record_api_sync_runs",
        json!({"provider":"ems2_cache","hospital_code":"roxwood","status":"synced","records_received":1}),
    )
    .await;
    assert_eq!(import_cached_records(records(), true, true).await?, (0, 0, 0, 0));
    assert!(import_cached_records(Vec::new(), true, true).await.is_err());
    let invalid: Vec<CachedRecord> = serde_json::from_value(json!([{
        "payload":{"id":"invalid","hospital":"alta","nama_pasien":"QA"},
        "record_code":"QA","patient_name":"QA"
    }]))
    .unwrap();
    assert!(import_cached_records(invalid, true, true).await.is_err());
    let row = db::query!("SELECT record_code FROM medical_center_source_cache WHERE hospital_code='roxwood' AND remote_record_id='cache-qa-1'")
        .select_one().await?.unwrap();
    assert_eq!(row.try_get::<String>("record_code")?, "MR-CACHE-QA-1");
    assert!(
        db::query!(
            "SELECT id FROM medical_records WHERE source_provider='medical_center' AND remote_record_id='cache-qa-1'"
        )
        .select_one()
        .await?
        .is_none()
    );
    let user = create!(UserRh {
        full_name: "Medical Center Cache QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/medical-center-records")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterRecords");
    app.get("/dashboard/medical-center-records/source/cache-qa-1")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterSource");
    app.get("/dashboard/medical-center-records/source/missing")
        .acting_as(&user)
        .await
        .assert_status(404);
    let replacement: Vec<CachedRecord> = serde_json::from_value(json!([{
        "payload":{"id":"cache-qa-2","hospital":"roxwood","nama_pasien":"QA Second"},
        "record_code":"MR-CACHE-QA-2","patient_name":"QA Second","event":"2026-12-17 11:00:00"
    }]))
    .unwrap();
    assert_eq!(import_cached_records(replacement, true, true).await?, (1, 1, 0, 1));
    app.get("/dashboard/medical-center-records/source/cache-qa-1")
        .acting_as(&user)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn medical_center_pull_stores_only_matching_hospital(app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let http = client::fake().with(
        "medical-center.test/*",
        json!({"data":[
        {"id":101,"hospital":"roxwood","nama_pasien":"QA Patient","tanggal_waktu":"2026-12-17 10:00:00"},
        {"id":102,"hospital":"alta","nama_pasien":"Other QA"}
    ],"meta":{"last_page":1}}),
    );
    let manager = create!(UserRh {
        full_name: "Medical Center QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={manager.id}::bigint")
        .statement()
        .await?;
    app.post("/dashboard/medical-center-monitoring/pull")
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_record_integrations",
        json!({"remote_record_id":"101","hospital_code":"roxwood","sync_state":"synced"}),
    )
    .await;
    app.assert_database_missing("medical_record_integrations", json!({"remote_record_id":"102"}))
        .await;
    app.assert_database_has(
        "medical_record_api_sync_runs",
        json!({"records_stored":1,"records_skipped":1,"status":"needs_review"}),
    )
    .await;
    http.assert_sent(|r| {
        r.url().contains("medical-center.test")
            && r.has_header("x-api-key", "qa-key")
            && r.header("authorization").is_none()
    });
    Ok(())
}

#[laravel::test]
async fn medical_center_pull_mirrors_clinical_fields_and_team_without_duplicates(
    app: Application,
) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let manager = create!(UserRh {
        full_name: "QA Center Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={manager.id}::bigint")
        .statement()
        .await?;
    let doctor = create!(UserRh {
        full_name: "QA Center Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "QA Center Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QA-DOCTOR' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET citizen_id='QA-ASSISTANT' WHERE id={assistant.id}")
        .statement()
        .await?;
    let http = client::fake().with("medical-center.test/*", json!({"data":[{
        "id":501,"hospital":"roxwood","nama_pasien":"QA Patient","tanggal_waktu":"2026-12-17 10:00:00",
        "jenis_operasi":"Operasi Mayor","tindakan_operasi":"QA Procedure","diagnosa":"QA Diagnosis",
        "dpjp":{"name":"QA Doctor","staff_id":"QA-DOCTOR"},
        "members":[{"name":"QA Doctor","staff_id":"QA-DOCTOR"},{"name":"RH - QA Assistant","staff_id":"QA-ASSISTANT"},
                   {"name":"QA Other","staff_id":"QA-DOCTOR"},{"name":"QA Other","staff_id":"QA-ASSISTANT"}],
        "assistants":["RH - QA Assistant (qa@example.test) [Roxwood]"],
        "medical_details":{"pasien":{"citizen_id":"QA-PATIENT","jenis_kelamin":"Male","dob":"2000-01-01"},"ttv":{"suhu":"37"}}
    }],"meta":{"last_page":1}}));
    for attempt in 0..2 {
        if attempt == 1 {
            app.assert_database_count("medical_record_assistants", 1).await;
            db::query!("DELETE FROM medical_record_assistants").statement().await?;
            db::query!("UPDATE medical_records SET assistant_id=NULL WHERE remote_record_id='501'")
                .statement()
                .await?;
        }
        app.post("/dashboard/medical-center-monitoring/pull")
            .acting_as(&manager)
            .await
            .assert_redirect();
    }
    let row =
        db::query!("SELECT id FROM medical_records WHERE source_provider='medical_center' AND remote_record_id='501'")
            .select_one()
            .await?
            .unwrap();
    let id: i32 = row.try_get("id")?;
    app.assert_database_has("medical_records",json!({"id":id,"doctor_id":doctor.id,"assistant_id":assistant.id,
        "patient_citizen_id":"QA-PATIENT","patient_gender":"Laki-laki","operasi_type":"major","remote_temperature":"37","remote_diagnosis":"QA Diagnosis"})).await;
    app.assert_database_count("medical_record_assistants", 1).await;
    app.assert_database_has(
        "medical_record_assistants",
        json!({"medical_record_id":id,"assistant_user_id":assistant.id}),
    )
    .await;
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn medical_center_sync_refreshes_source_report_format(_app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let response = json!({"data":[{
        "id":903,"hospital":"roxwood","nama_pasien":"QA Report",
        "tanggal_waktu":"2026-12-17 10:00:00","tindakan_operasi":"QA Procedure",
        "medical_details":{"anamnesis":{"keluhan_utama":"First & second\nThird <line>"},
            "obat_obatan":["Medication A","Medication B","Medication A"]}
    }],"meta":{"current_page":1,"last_page":1,"total":1}});
    let _http = client::fake().with("medical-center.test/*", response);
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    db::query!("UPDATE medical_records SET medical_result_html='old report' WHERE remote_record_id='903' AND source_provider='medical_center'")
        .statement().await?;
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    let row = db::query!("SELECT medical_result_html FROM medical_records WHERE remote_record_id='903' AND source_provider='medical_center'")
        .select_one().await?.unwrap();
    let html: String = row.try_get("medical_result_html")?;
    assert!(html.contains(
        "<p><strong>Anamnesis / Keluhan Utama:</strong> Keluhan Utama: First &amp; second<br />\nThird &lt;line&gt;</p>"
    ));
    assert!(html.contains("<p><strong>Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik):</strong> -</p>"));
    assert!(html.contains("<p><strong>Obat-Obatan Post Operasi:</strong> Medication A<br />\nMedication B</p>"));
    Ok(())
}

#[laravel::test]
async fn medical_center_refresh_preserves_ems2_verified_assistants(_app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let mut ids = Vec::new();
    for (name, citizen) in [
        ("QA Verified", "QA-VERIFIED"),
        ("QA Old", "QA-OLD"),
        ("QA New", "QA-NEW"),
    ] {
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "roxwood"
        })
        .await?;
        db::query!("UPDATE user_rh SET citizen_id={citizen} WHERE id={user.id}")
            .statement()
            .await?;
        ids.push(user.id as i32);
    }
    let first = json!({"id": 9901, "hospital": "roxwood", "nama_pasien": "QA Patient", "tanggal_waktu": "2026-12-17 10:00:00",
        "tindakan_operasi": "QA First", "assistants": [{"staff_id":"QA-VERIFIED"},{"staff_id":"QA-OLD"}]});
    let second = json!({"id": 9901, "hospital": "roxwood", "nama_pasien": "QA Patient", "tanggal_waktu": "2026-12-17 10:00:00",
        "tindakan_operasi": "QA Second", "assistants": [{"staff_id":"QA-NEW"},{"staff_id":"QA-VERIFIED"}]});
    let _first_http = client::fake().with("medical-center.test/*", json!({"data":[first],"meta":{"last_page":1}}));
    assert_eq!(
        app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
        "synced"
    );
    let record: i32 =
        db::query!("SELECT id FROM medical_records WHERE source_provider='medical_center' AND remote_record_id='9901'")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    let verified = ids[0];
    let old = ids[1];
    let new = ids[2];
    db::query!("UPDATE medical_record_assistants SET ems2_verified=true WHERE medical_record_id={record} AND assistant_user_id={verified}")
        .statement().await?;
    drop(_first_http);
    let _second_http = client::fake().with("medical-center.test/*", json!({"data":[second],"meta":{"last_page":1}}));
    for attempt in 0..2 {
        assert_eq!(
            app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
            "synced"
        );
        if attempt == 0 {
            db::query!("DELETE FROM disciplinary_point_reduction_requests WHERE medical_record_id IN (SELECT id FROM medical_records WHERE source_provider='medical_center' AND remote_record_id='9901')")
                .statement().await?;
        }
    }
    let rows = db::query!("SELECT assistant_user_id FROM medical_record_assistants WHERE medical_record_id={record}")
        .select()
        .await?;
    let actual = rows
        .into_iter()
        .map(|r| r.try_get::<i32>("assistant_user_id"))
        .collect::<laravel::Result<Vec<_>>>()?;
    assert_eq!(actual.len(), 2);
    assert!(actual.contains(&verified) && actual.contains(&new) && !actual.contains(&old));
    Ok(())
}

#[laravel::test]
async fn medical_center_monitor_requires_executive_division_or_programmer(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Monitor Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/medical-center-monitoring")
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post("/dashboard/medical-center-monitoring/pull")
        .acting_as(&manager)
        .await
        .assert_forbidden();
    db::query!("UPDATE user_rh SET division='Divisi Executive' WHERE id={manager.id}::bigint")
        .statement()
        .await?;
    app.get("/dashboard/medical-center-monitoring")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterMonitor");
    let programmer = create!(UserRh {
        full_name: "dr. Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/medical-center-monitoring")
        .acting_as(&programmer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterMonitor");
    Ok(())
}

#[laravel::test]
async fn medical_center_mirror_creates_missing_reductions_without_duplicates(_app: Application) -> laravel::Result<()> {
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() != Ok("https://medical-center.test/records") {
        return Ok(());
    }
    let _lock = PULL_TEST_LOCK.lock().await;
    let doctor = create!(UserRh {
        full_name: "Mirror Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Mirror Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QA-MIRROR-D' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET citizen_id='QA-MIRROR-A' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by)
        VALUES ('QA-MIRROR-D',{doctor.id}::int,'QA',CURRENT_DATE,20,{doctor.id}::int),
               ('QA-MIRROR-A',{assistant.id}::int,'QA',CURRENT_DATE,20,{doctor.id}::int)"#
    )
    .statement()
    .await?;
    let record = json!({"id": 9901, "hospital":"roxwood", "nama_pasien":"QA Patient",
        "tanggal_waktu":"2025-04-28 10:00:00", "jenis_operasi":"Operasi Mayor",
        "tindakan_operasi":"QA Procedure", "dpjp":{"name":"Mirror Doctor QA","staff_id":"QA-MIRROR-D"},
        "members":[{"name":"Mirror Doctor QA","staff_id":"QA-MIRROR-D"},
                   {"name":"RH - Mirror Assistant QA","staff_id":"QA-MIRROR-A"}],
        "medical_details":{"tim":{"asisten_1":"RH - Mirror Assistant QA (qa@example.test) [Roxwood]"}}});
    let _http = client::fake().with("medical-center.test/*", json!({"data":[record],"meta":{"last_page":1}}));
    for _ in 0..2 {
        assert_eq!(
            app::http::handlers::medical_center_monitor::pull_unit("roxwood").await?,
            "synced"
        );
    }
    let rows = db::query!("SELECT subject_user_id,reduction_type FROM disciplinary_point_reduction_requests r JOIN medical_records m ON m.id=r.medical_record_id WHERE m.source_provider='medical_center' AND m.remote_record_id='9901'")
        .select().await?;
    assert_eq!(rows.len(), 2);
    for row in rows {
        let id: i32 = row.try_get("subject_user_id")?;
        assert!(id == doctor.id as i32 || id == assistant.id as i32);
        let kind: String = row.try_get("reduction_type")?;
        assert_eq!(
            kind,
            if id == doctor.id as i32 {
                "dpjp_major"
            } else {
                "assistant_major"
            }
        );
    }
    Ok(())
}

#[laravel::test]
async fn medical_center_monitor_uses_roxwood_for_executive_from_another_unit(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Alta Executive Monitor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={manager.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-center-monitoring")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalCenterMonitor")
        .equals("unit", "roxwood");
    if std::env::var("EMS_MEDICAL_CENTER_URL").as_deref() == Ok("https://medical-center.test/records") {
        let _lock = PULL_TEST_LOCK.lock().await;
        let http = client::fake().with("medical-center.test/*", json!({"data":[],"meta":{"last_page":1}}));
        app.post("/dashboard/medical_center_records_monitor.php")
            .acting_as(&manager)
            .form([("action", "manual_pull")])
            .await
            .assert_redirect();
        http.assert_sent(|request| request.url().contains("hospital=roxwood"));
        app.assert_database_has(
            "medical_record_api_sync_runs",
            json!({"provider":"medical_center","hospital_code":"roxwood"}),
        )
        .await;
    }
    Ok(())
}
