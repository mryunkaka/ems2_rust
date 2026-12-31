use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn cross_unit_operation_team_can_view_its_own_services(app: Application) -> laravel::Result<()> {
    let recorder = create!(UserRh {
        full_name: "Cross Unit Recorder QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "Cross Unit Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Cross Unit Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
      VALUES ('OPERASI','OP_BESAR','Cross Unit QA','FIXED',30000,0,'BILLING')"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-services")
        .acting_as(&recorder)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.name", "Cross Unit Assistant QA");
    app.post("/dashboard/medical-services")
        .acting_as(&recorder)
        .json(
            json!({"service_type":"Operasi","service_detail":"Besar","operasi_tingkat":"Ringan",
            "dpjp":doctor.id,"team":[assistant.id]}),
        )
        .await
        .assert_redirect_to("/dashboard/medical-services");
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&assistant)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales.0.payment", "cash");
    let sale = db::query!("SELECT id FROM ems_sales WHERE medic_name={assistant.full_name}")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = sale.try_get("id")?;
    app.post("/dashboard/medical-services/delete")
        .acting_as(&assistant)
        .json(json!({"ids":[id],"reason":"Cross unit QA"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/ems_services.php")
        .acting_as(&recorder)
        .form([
            ("service_type", "Operasi"),
            ("service_detail", "Besar"),
            ("operasi_tingkat", "Ringan"),
            ("dpjp_name", "Cross Unit Doctor QA"),
            ("team_names[]", "Cross Unit Assistant QA"),
        ])
        .await
        .assert_redirect_to("/dashboard/medical-services");
    Ok(())
}

#[laravel::test]
async fn co_assistants_can_be_dpjp_but_paramedics_cannot(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "QA DPJP Recorder",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let co_asst = create!(UserRh {
        full_name: "QA Co Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let paramedic = create!(UserRh {
        full_name: "QA Paramedic DPJP",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='(Co.Ast)' WHERE id={co_asst.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={paramedic.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
        VALUES ('OPERASI','OP_KECIL','QA Minor','FIXED',100,100,'BILLING')"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-services")
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.position", "co_asst");
    app.post("/dashboard/medical-services")
        .acting_as(&actor)
        .json(json!({"service_type":"Operasi","service_detail":"Kecil","operasi_tingkat":"Ringan","dpjp":co_asst.id}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems_service_team_members",
        json!({"user_id":co_asst.id,"member_role":"doctor"}),
    )
    .await;
    app.post("/dashboard/medical-services")
        .acting_as(&actor)
        .json(json!({"service_type":"Operasi","service_detail":"Kecil","operasi_tingkat":"Ringan","dpjp":paramedic.id}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn ordinary_and_plastic_services_keep_the_recorder_identity_after_a_name_change(
    app: Application,
) -> laravel::Result<()> {
    let recorder = create!(UserRh {
        full_name: "QA Original Recorder",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Replacement Recorder",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
        VALUES ('PINGSAN','PP_RS','QA Rate','FIXED',100,100,'CASH')"
    )
    .statement()
    .await?;
    for (kind, detail) in [("Pingsan", "RS"), ("Plastik", "Operasi Plastik")] {
        app.post("/dashboard/medical-services")
            .acting_as(&recorder)
            .json(json!({"service_type":kind,"service_detail":detail}))
            .await
            .assert_redirect();
    }
    db::query!("UPDATE user_rh SET full_name='QA New Recorder' WHERE id={recorder.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET full_name='QA Original Recorder' WHERE id={other.id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales", json!([]));
    let count = db::query!(
        "SELECT count(*)::bigint AS count FROM ems_service_team_members
         WHERE user_id={recorder.id} AND member_role='recorder'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("count")?;
    assert_eq!(count, 3);
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&recorder)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales.0.total", 10140);
    Ok(())
}

#[laravel::test]
async fn operation_links_each_payment_to_its_medic_and_allows_no_team(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "QA Service Recorder",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "QA Shared Name",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Other Account",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "QA Team Member",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
        VALUES ('OPERASI','OP_BESAR','QA Operation','FIXED',30000,30000,'BILLING')"
    )
    .statement()
    .await?;
    let url = "/dashboard/medical-services";
    app.post(url)
        .acting_as(&staff)
        .json(json!({"service_type":"Operasi","service_detail":"Besar",
        "operasi_tingkat":"Ringan","dpjp":doctor.id,"team":[assistant.id]}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems_service_team_members",
        json!({
            "user_id":doctor.id,"member_role":"doctor","share_amount":7500
        }),
    )
    .await;
    db::query!("UPDATE user_rh SET full_name='QA Renamed Doctor' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET full_name='QA Shared Name' WHERE id={other.id}")
        .statement()
        .await?;
    app.assert_database_has(
        "ems_service_team_members",
        json!({
            "user_id":assistant.id,"member_role":"team","share_amount":7500
        }),
    )
    .await;
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales", json!([]));
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&assistant)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales.0.total", 7500);
    app.post(url)
        .acting_as(&staff)
        .json(json!({"service_type":"Operasi","service_detail":"Besar",
        "operasi_tingkat":"Ringan","dpjp":doctor.id,"team":[]}))
        .await
        .assert_redirect();
    app.post(url)
        .acting_as(&staff)
        .json(json!({"service_type":"Operasi","service_detail":"Besar",
        "operasi_tingkat":"Ringan","team":[]}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn medical_item_recap_includes_visible_linked_sales_in_the_current_unit(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Item Recap QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let sale: i32 = db::query!(
        "INSERT INTO ems_sales (service_type,service_detail,price,total,unit_code,medic_name,medic_jabatan,medicine_usage,created_at)
         VALUES ('Pingsan','RS',100,100,'roxwood','Other QA Medic','Staff','P3K + Gauze, Gauze',
           CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') RETURNING id"
    ).select_one().await?.unwrap().try_get("id")?;
    db::query!("INSERT INTO ems_service_team_members (sale_id,user_id,member_role,share_amount) VALUES ({sale},{medic.id},'team',100)")
        .statement().await?;
    db::query!(
        "INSERT INTO ems_sales (service_type,service_detail,price,total,unit_code,medic_name,medic_jabatan,medicine_usage,created_at)
         VALUES ('Pingsan','RS',100,100,'other-unit','Item Recap QA Medic','Staff','P3K',
           CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    ).statement().await?;
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("items.0.name", "Gauze")
        .equals("items.0.count", 1)
        .equals("items.1.name", "P3K")
        .equals("items.1.count", 1);
    Ok(())
}

#[laravel::test]
async fn plastic_surgery_records_separate_cash_and_billing(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Plastic Surgery QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={staff.id}")
        .statement()
        .await?;
    app.post("/dashboard/medical-services")
        .acting_as(&staff)
        .json(json!({"service_type":"Plastik","service_detail":"Operasi Plastik","patient_name":"QA Patient"}))
        .await
        .assert_redirect();
    for payment in ["cash", "billing"] {
        app.assert_database_has(
            "ems_sales",
            json!({"service_type":"Plastik","payment_type":payment,"total":10140,
                "medic_name":"Plastic Surgery QA","medic_jabatan":"Dokter Umum","location":"4017"}),
        )
        .await;
    }
    let count = db::query!("SELECT count(*)::bigint AS count FROM ems_sales WHERE medic_name='Plastic Surgery QA'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("count")?;
    assert_eq!(count, 2);
    Ok(())
}

#[laravel::test]
async fn medical_service_ranges_follow_operation_levels_and_preview(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Range QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "Range QA Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Range QA Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
      VALUES ('OPERASI','OP_BESAR','Range QA','RANGE',1000,1900,'BILLING'),
             ('OPERASI','OP_KECIL','Fixed operation QA','FIXED',1000,1900,'BILLING'),
             ('PERTOLONGAN','PP_RS','Range Pingsan','RANGE',100,200,'CASH'),
             ('PERTOLONGAN','BLEEDING_OBAT','Range Obat','RANGE',10,20,'CASH')"
    )
    .statement()
    .await?;
    let preview = app
        .post("/dashboard/medical-services/preview")
        .acting_as(&staff)
        .json(json!({"service_type":"Pingsan","service_detail":"RS","meds":["Head","Body"]}))
        .await;
    preview.assert_ok();
    let preview: serde_json::Value = serde_json::from_str(&preview.text())?;
    let base = preview["base"].as_i64().unwrap();
    let medicine = preview["medicine_rate"].as_i64().unwrap();
    assert!((100..=200).contains(&base));
    assert!((10..=20).contains(&medicine));
    assert_eq!(preview["total"].as_i64(), Some(base + medicine * 2));
    for (level, low, high) in [("Ringan", 1000, 1300), ("Sedang", 1301, 1600), ("Berat", 1601, 1900)] {
        let fixed_preview = app
            .post("/dashboard/medical-services/preview")
            .acting_as(&staff)
            .json(json!({"service_type":"Operasi","service_detail":"Kecil","operasi_tingkat":level}))
            .await;
        fixed_preview.assert_ok();
        let fixed_preview: serde_json::Value = serde_json::from_str(&fixed_preview.text())?;
        assert!((low..=high).contains(&fixed_preview["total"].as_i64().unwrap()));
        app.post("/dashboard/medical-services")
            .acting_as(&staff)
            .json(
                json!({"service_type":"Operasi","service_detail":"Besar","operasi_tingkat":level,
              "dpjp":doctor.id,"team":[assistant.id],"total":1}),
            )
            .await
            .assert_redirect();
        let row = db::query!("SELECT sum(total)::integer AS total FROM ems_sales WHERE operasi_tingkat={level}")
            .select_one()
            .await?
            .unwrap();
        let total: i32 = row.try_get("total")?;
        assert!((low..=high).contains(&i64::from(total)));
    }
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales", json!([]));
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&doctor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales.0.service", "Operasi");
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&assistant)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales.0.payment", "cash");
    db::query!(
        "UPDATE user_rh SET cuti_status='active',
        cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,
        cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date WHERE id={staff.id}"
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-services")
        .acting_as(&staff)
        .await
        .assert_redirect_to("/dashboard/leave-requests");
    app.post("/dashboard/medical-services/preview")
        .acting_as(&staff)
        .json(json!({"service_type":"Pingsan","service_detail":"RS"}))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn medical_services_use_server_rates_and_audit_deletion(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Service QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh {
        full_name: "Service QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(r#"INSERT INTO medical_regulations
      (category,code,name,price_type,price_min,price_max,cash_amount,cash_max_amount,billing_amount,billing_max_amount,payment_type,is_active)
      VALUES ('PERTOLONGAN','PP_RS','QA','FIXED',700,0,700,0,0,0,'CASH',1),
      ('PERTOLONGAN','BLEEDING_OBAT','QA obat','FIXED',50,0,50,0,0,0,'CASH',1)"#)
      .statement().await?;
    app.get("/dashboard/medical-services")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("MedicalServices");
    app.post("/dashboard/medical-services")
        .acting_as(&staff)
        .json(json!({"service_type":"Pingsan","service_detail":"RS","meds":["Head","Body"],"total":1}))
        .await
        .assert_redirect_to("/dashboard/medical-services");
    app.assert_database_has("ems_sales", json!({"service_type":"Pingsan","total":800,"price":700}))
        .await;
    let row = db::query!("SELECT id FROM ems_sales WHERE medic_name={staff.full_name}")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    app.post("/dashboard/medical-services/delete")
        .acting_as(&staff)
        .json(json!({"ids":[id],"reason":"QA correction"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/medical-services/delete")
        .acting_as(&manager)
        .json(json!({"ids":[id],"reason":"QA correction"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems_service_deletion_audits",
        json!({"sale_id":id,"reason":"QA correction"}),
    )
    .await;
    app.post("/dashboard/medical-services")
        .acting_as(&staff)
        .json(json!({"service_type":"Pingsan","service_detail":"invalid"}))
        .await
        .assert_status(422);
    let doctor = create!(UserRh {
        full_name: "Service QA Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Service QA Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO medical_regulations
      (category,code,name,price_type,price_min,price_max,cash_amount,cash_max_amount,billing_amount,billing_max_amount,payment_type,is_active)
      VALUES ('OPERASI','OP_BESAR','QA Operasi','FIXED',30000,0,18000,0,12000,0,'BILLING',1)"#).statement().await?;
    app.post("/dashboard/medical-services")
        .acting_as(&staff)
        .json(
            json!({"service_type":"Operasi","service_detail":"Besar","operasi_tingkat":"Ringan",
          "patient_name":"QA Patient","dpjp":doctor.id,"team":[assistant.id]}),
        )
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems_sales",
        json!({"service_type":"Operasi","total":15000,"payment_type":"billing",
            "medic_name":"Service QA Doctor","medic_jabatan":"DPJP","medicine_usage":"Billing Operasi"}),
    )
    .await;
    app.assert_database_has(
        "ems_sales",
        json!({"total":7500,"payment_type":"cash","medic_name":"Service QA Doctor",
            "medicine_usage":"Jasa Dokter Operasi"}),
    )
    .await;
    app.assert_database_has(
        "ems_sales",
        json!({"total":7500,"payment_type":"cash","medic_name":"Service QA Assistant",
            "medic_jabatan":"Tim Operasi","medicine_usage":"Jasa Tim Operasi"}),
    )
    .await;
    app.post("/dashboard/medical-services")
        .acting_as(&staff)
        .json(
            json!({"service_type":"Operasi","service_detail":"Besar","operasi_tingkat":"Ringan",
          "dpjp":doctor.id,"team":[doctor.id]}),
        )
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn medical_services_and_pharmacy_support_calendar_month(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "QA Calendar Month",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={staff.id}")
        .statement()
        .await?;
    let dates = db::query!(
        r#"SELECT date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS first,
        (date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')+interval '1 month')::date-1 AS last"#
    )
    .select_one()
    .await?
    .unwrap();
    let first: String = dates.try_get("first")?;
    let last: String = db::query!(
        r#"SELECT ((date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
        +interval '1 month')::date-1)::text AS last"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("last")?;
    for path in [
        "/dashboard/medical-services?range=month1",
        "/dashboard/pharmacy-summary?range=month1",
    ] {
        app.get(path)
            .acting_as(&staff)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("range", "month1")
            .equals("from", first.clone())
            .equals("to", last.clone());
    }
    Ok(())
}

#[laravel::test]
async fn source_deleted_services_are_hidden_without_removing_local_history(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "QA Service Visibility",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let name = staff.full_name.clone();
    let sale = db::query!(r#"INSERT INTO ems_sales
        (service_type,service_detail,price,total,payment_type,medic_name,medic_jabatan,unit_code,created_at)
        VALUES ('Pingsan','RS',700,700,'cash',{name},'Paramedic','roxwood',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
        RETURNING id"#).select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!(
        r#"INSERT INTO ems2_medical_service_links(source_id,local_sale_id,source_snapshot,source_deleted)
        VALUES (99999,{sale},'{{}}'::jsonb,true)"#
    )
    .statement()
    .await?;
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales", json!([]));
    app.assert_database_has("ems_sales", json!({"id":sale,"total":700}))
        .await;
    db::query!("UPDATE ems2_medical_service_links SET source_deleted=false WHERE source_id=99999")
        .statement()
        .await?;
    app.get("/dashboard/medical-services?range=today")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sales.0.id", sale);
    Ok(())
}

#[laravel::test]
async fn service_location_follows_source_fallbacks(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "QA Location Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO medical_regulations (category,code,name,price_type,price_min,payment_type)
      VALUES ('PERTOLONGAN','TR_LUAR','QA Treatment','FIXED',100,'CASH'),
             ('KEMATIAN','PEMAKAMAN','QA Burial','FIXED',200,'CASH')"#
    )
    .statement()
    .await?;
    for (kind, detail) in [("Treatment", "Luar"), ("Kematian", "Pemakaman")] {
        app.post("/dashboard/medical-services")
            .acting_as(&staff)
            .json(json!({"service_type":kind,"service_detail":detail}))
            .await
            .assert_redirect();
    }
    app.assert_database_has("ems_sales", json!({"service_type":"Treatment","location":"4017"}))
        .await;
    let burial =
        db::query!("SELECT location FROM ems_sales WHERE service_type='Kematian' AND medic_name='QA Location Staff'")
            .select_one()
            .await?
            .unwrap();
    assert_eq!(burial.try_get::<Option<String>>("location")?, None);
    app.post("/dashboard/medical-services")
        .acting_as(&staff)
        .json(json!({"service_type":"Treatment","service_detail":"Luar","location":"ABCD"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn medical_service_legacy_preview_accepts_browser_form_data(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    let staff = create!(UserRh {
        full_name: "Price Preview QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
        VALUES ('PERTOLONGAN','PP_RS','QA Base','FIXED',100,100,'CASH'),
               ('PERTOLONGAN','BLEEDING_PELURU','QA Bullet','FIXED',25,25,'CASH')"
    )
    .statement()
    .await?;
    let response = app
        .post("/ajax/ems_preview_price.php")
        .acting_as(&staff)
        .attach("unused", Attachment::fake_image("qa.png", 8, 8))
        .form([
            ("service_type", "Pingsan"),
            ("service_detail", "RS"),
            ("is_gunshot", "1"),
            ("meds[]", "Head"),
            ("meds[]", "Body"),
        ])
        .await;
    response.assert_ok();
    let body: serde_json::Value = serde_json::from_str(&response.text())?;
    assert_eq!(body["success"], true);
    assert_eq!(body["total"], 150);
    assert_eq!(body["breakdown"]["base_price"], 100);
    assert_eq!(body["breakdown"]["medicine"]["count"], 2);
    assert_eq!(body["breakdown"]["medicine"]["per_item"], 25);
    assert_eq!(body["breakdown"]["medicine"]["type"], "PELURU");
    db::query!("INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type) VALUES ('RAWAT_INAP','RI_REG','QA Ward','FIXED',80,80,'CASH')")
        .statement().await?;
    app.post("/ajax/ems_preview_price.php")
        .acting_as(&staff)
        .form([
            ("service_type", "Rawat Inap"),
            ("service_detail", "Reguler"),
            ("qty", "3"),
        ])
        .await
        .assert_json_path("total", 240)
        .assert_json_path("breakdown.base_price", 0);
    app.post("/ajax/ems_preview_price.php")
        .acting_as(&staff)
        .form([("service_type", "Unknown"), ("service_detail", "RS")])
        .await
        .assert_ok()
        .assert_json_path("success", false);
    Ok(())
}

#[laravel::test]
async fn legacy_bulk_delete_maps_source_ids_and_preserves_audit(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Service Bulk Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Service Bulk Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let sale = db::query!("INSERT INTO ems_sales (service_type,service_detail,price,total,unit_code,medic_name,medic_jabatan) VALUES ('Pingsan','RS',100,100,'qa-unit','QA','Staff') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let other = db::query!("INSERT INTO ems_sales (service_type,service_detail,price,total,unit_code,medic_name,medic_jabatan) VALUES ('Pingsan','RS',200,200,'other-unit','QA','Staff') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO ems2_medical_service_links(source_id,local_sale_id,source_snapshot) VALUES (900001,{sale},'{{}}'::jsonb),(900002,{other},'{{}}'::jsonb)")
        .statement().await?;
    let route = "/dashboard/rekap_delete_bulk.php";
    app.post(route)
        .acting_as(&staff)
        .json(json!({"ids":[900001]}))
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&manager)
        .form([("ids[]", "900001"), ("ids[]", "900002"), ("ids[]", "900001")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems_service_deletion_audits",
        json!({"sale_id":sale,"deleted_by":manager.id}),
    )
    .await;
    app.assert_database_has(
        "ems2_medical_service_links",
        json!({"source_id":900001,"local_sale_id":null}),
    )
    .await;
    app.assert_database_has("ems_sales", json!({"id":other,"total":200}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_service_forms_use_server_rates_and_resolve_team_names(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Legacy Service Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "Legacy Service Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let assistant = create!(UserRh {
        full_name: "Legacy Service Assistant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={doctor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={assistant.id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO medical_regulations (category,code,name,price_type,price_min,price_max,payment_type)
        VALUES ('PERTOLONGAN','PP_RS','QA','FIXED',100,100,'CASH'),
               ('PERTOLONGAN','BLEEDING_PELURU','QA','FIXED',25,25,'CASH'),
               ('OPERASI','OP_BESAR','QA','FIXED',30000,30000,'BILLING')"#
    )
    .statement()
    .await?;
    let route = "/dashboard/ems_services.php";
    app.post(route)
        .acting_as(&staff)
        .form([
            ("service_type", "Pingsan"),
            ("service_detail", "RS"),
            ("is_gunshot", "1"),
            ("meds[]", "Head"),
            ("meds[]", "Body"),
            ("total", "1"),
            ("qty", "1"),
            ("patient_name", "QA Patient"),
            ("location", "4017"),
            ("operasi_tingkat", ""),
            ("payment_type", ""),
            ("dpjp_name", ""),
        ])
        .await
        .assert_redirect_to("/dashboard/medical-services");
    app.assert_database_has(
        "ems_sales",
        json!({"service_type":"Pingsan","total":150,"medic_name":"Legacy Service Staff"}),
    )
    .await;
    app.post(route)
        .acting_as(&staff)
        .form([
            ("service_type", "Operasi"),
            ("service_detail", "Besar"),
            ("operasi_tingkat", "Ringan"),
            ("dpjp_name", "Legacy Service Doctor"),
            ("team_names[]", ""),
            ("team_names[]", "Legacy Service Assistant"),
            ("payment_type", "billing"),
            ("patient_name", "QA Patient"),
            ("total", "1"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems_sales",
        json!({"service_type":"Operasi","total":15000,"medic_name":"Legacy Service Doctor","payment_type":"billing"}),
    )
    .await;
    app.assert_database_has(
        "ems_sales",
        json!({"service_type":"Operasi","total":7500,"medic_name":"Legacy Service Assistant","payment_type":"cash"}),
    )
    .await;
    app.post(route)
        .acting_as(&staff)
        .form([
            ("service_type", "Operasi"),
            ("service_detail", "Besar"),
            ("operasi_tingkat", "Ringan"),
            ("dpjp_name", "Unknown"),
            ("team_names[]", "Legacy Service Assistant"),
        ])
        .await
        .assert_redirect();
    Ok(())
}
