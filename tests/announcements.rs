use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn announcement_management_and_display_follow_selected_unit(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Announcement Unit QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let _alta = create!(UserRh {
        full_name: "Announcement Alta QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET can_view_all_units=1,division='Medis' WHERE id={manager.id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Announcement Unit QA","pin":"1234"}))
        .await;
    let selected = app
        .get("/dashboard/announcements?unit=alta")
        .with_cookies_from(&login)
        .await;
    selected
        .assert_ok()
        .assert_inertia()
        .equals("users.0.name", "Announcement Alta QA");
    app.post("/dashboard/announcements").with_cookies_from(&login).with_cookies_from(&selected)
        .json(json!({"title":"Alta Notice","message":"QA","target_type":"scope","scope":"Medis","frequency":"every_visit"}))
        .await.assert_redirect();
    let notice = laravel::db::query!("SELECT id,unit_code FROM announcements WHERE title='Alta Notice'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = notice.try_get("id")?;
    assert_eq!(notice.try_get::<String>("unit_code")?, "alta");
    let own = laravel::db::query!("INSERT INTO announcements (unit_code,title,message,target_type,target_user_id,frequency) VALUES ('roxwood','Roxwood Notice','QA','user',{manager.id}::bigint,'every_visit') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.get("/dashboard")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("active_announcements.0.title", "Alta Notice");
    app.post(&format!("/dashboard/announcements/{own}/toggle"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_not_found();
    app.post(&format!("/dashboard/announcements/{id}/toggle"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_redirect();
    laravel::db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={manager.id}")
        .statement()
        .await?;
    app.post(&format!("/dashboard/announcements/{id}/delete"))
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn announcements_target_users_and_persist_once_dismissals(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Announcement QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Announcement QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Announcement QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other-unit"
    })
    .await?;
    let form = json!({ "title": "QA Notice", "message": "QA message", "target_type": "user",
        "target_id": staff.id, "frequency": "once" });
    app.post("/dashboard/announcements")
        .acting_as(&staff)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/announcements")
        .acting_as(&manager)
        .json(form)
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM announcements WHERE title = 'QA Notice'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    app.get("/dashboard")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("active_announcements.0.title", "QA Notice");
    app.assert_database_has(
        "announcement_dismissals",
        json!({ "announcement_id": id, "user_id": staff.id }),
    )
    .await;
    app.get("/dashboard")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .missing("active_announcements.0");
    let path = format!("/dashboard/announcements/{id}/dismiss");
    app.post(&path).acting_as(&other).await.assert_not_found();
    app.post(&path).acting_as(&staff).await.assert_redirect();
    app.assert_database_has(
        "announcement_dismissals",
        json!({ "announcement_id": id, "user_id": staff.id }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn announcement_frequencies_follow_page_and_login_sessions(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Announcement Frequency QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-frequency"
    })
    .await?;
    let id = user.id as i32;
    db::query!(
        r#"INSERT INTO announcements (unit_code,title,message,target_type,target_user_id,frequency)
        VALUES ('qa-frequency','Login notice','Message','user',{id},'every_login')"#
    )
    .statement()
    .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Announcement Frequency QA","pin":"1234"}))
        .await;
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("active_announcements.0.title", "Login notice");
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_inertia()
        .missing("active_announcements.0");
    db::query!(r#"UPDATE announcements SET frequency='every_visit' WHERE target_user_id={id}"#)
        .statement()
        .await?;
    for _ in 0..2 {
        app.get("/dashboard")
            .with_cookies_from(&login)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("active_announcements.0.title", "Login notice");
    }
    Ok(())
}

#[laravel::test]
async fn legacy_announcements_restrict_broadcast_and_mirror_audience_to_inbox(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Announcement Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let executive = create!(UserRh {
        full_name: "Announcement Executive",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Announcement Medical",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Announcement Other Unit",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other-unit"
    })
    .await?;
    let executive_id = executive.id as i32;
    let medic_id = medic.id as i32;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={executive_id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={medic_id}")
        .statement()
        .await?;
    let route = "/dashboard/announcement_manage_action.php";
    app.post(route)
        .acting_as(&manager)
        .form([("action", "quick_broadcast_update")])
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&manager)
        .form([
            ("action", "create"),
            ("title", "Broad QA"),
            ("message", "QA"),
            ("target_type", "scope"),
            ("target_scope", "All Divisi"),
            ("frequency", "once"),
        ])
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&executive)
        .form([
            ("action", "create"),
            ("title", "Medical QA"),
            ("message", "QA message"),
            ("target_type", "scope"),
            ("target_scope", "Medis"),
            ("frequency", "once"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":medic.id,"title":"Pengumuman: Medical QA","type":"announcement"}),
    )
    .await;
    app.post(route)
        .acting_as(&executive)
        .form([("action", "quick_broadcast_update")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":manager.id,"title":"Pengumuman: Ada Update Baru"}),
    )
    .await;
    let row = db::query!("SELECT id FROM announcements WHERE title='Ada Update Baru'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let key = id.to_string();
    app.post(route)
        .acting_as(&executive)
        .form([("action", "toggle_active"), ("id", key.as_str())])
        .await
        .assert_redirect();
    app.assert_database_has("announcements", json!({"id":id,"is_active":0}))
        .await;
    app.post(route)
        .acting_as(&executive)
        .form([("action", "delete"), ("id", key.as_str())])
        .await
        .assert_redirect();
    let other_id = other.id as i32;
    let leaked: i64 =
        db::query!("SELECT COUNT(*)::bigint AS count FROM user_inbox WHERE user_id={other_id} AND type='announcement'")
            .select_one()
            .await?
            .unwrap()
            .try_get("count")?;
    assert_eq!(leaked, 0);
    Ok(())
}

#[laravel::test]
async fn division_lookups_work_across_dashboard_resources(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;

    db::query!("UPDATE user_rh SET division='Executive' WHERE id={director.id}")
        .statement()
        .await?;

    for path in [
        "/dashboard/forensic-access",
        "/dashboard/pharmacy-billing-audit",
        "/dashboard/cooperation-inputs",
        "/dashboard/announcements",
        "/dashboard/forensic/medical",
        "/dashboard/secretary/files",
        "/dashboard/announcements",
    ] {
        app.get(path).acting_as(&director).await.assert_ok();
    }

    Ok(())
}

#[laravel::test]
async fn announcement_permissions_accept_legacy_manager_roles_and_restrict_quick_broadcast(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Announcement Probation QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Probation Manager",
        unit_code: "roxwood"
    })
    .await?;
    let executive = create!(UserRh {
        full_name: "Announcement Executive QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={executive.id}")
        .statement()
        .await?;
    app.get("/dashboard/announcements")
        .acting_as(&manager)
        .await
        .assert_ok();
    let route = "/dashboard/announcement_manage_action.php";
    app.post(route)
        .acting_as(&manager)
        .form([("action", "quick_broadcast_update")])
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&executive)
        .form([("action", "quick_broadcast_update")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "announcements",
        json!({
            "title": "Ada Update Baru", "target_scope": "All Divisi", "frequency": "once", "unit_code": "roxwood"
        }),
    )
    .await;
    Ok(())
}
