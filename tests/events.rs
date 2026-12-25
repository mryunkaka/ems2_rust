use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_event_group_form_generates_and_replaces_groups(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "General Affair" {
        full_name: "QA Group Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Group Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let event = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('Group QA','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let id: i32 = event.try_get("id")?;
    db::query!("INSERT INTO event_participants (event_id,user_id) VALUES ({id},{staff.id})")
        .statement()
        .await?;
    let path = format!("/dashboard/event_participants.php?event_id={id}");
    let fields = [
        ("group_size", "2"),
        ("male_count", "0"),
        ("female_count", "0"),
        ("generate_group", ""),
    ];
    app.post(&path).form(fields).await.assert_redirect();
    app.post(&path).acting_as(&staff).form(fields).await.assert_status(403);
    app.post(&path).acting_as(&manager).form(fields).await.assert_redirect();
    let original_id: i32 = db::query!("SELECT id FROM event_groups WHERE event_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    app.post(&path).acting_as(&manager).form(fields).await.assert_redirect();
    let groups = db::query!("SELECT id FROM event_groups WHERE event_id={id}")
        .select()
        .await?;
    assert_eq!(groups.len(), 1);
    assert_ne!(groups[0].try_get::<i32>("id")?, original_id);
    let count = db::query!("SELECT count(*) AS total FROM event_group_members WHERE event_group_id IN (SELECT id FROM event_groups WHERE event_id={id})")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(count.try_get::<i64>("total")?, 1);
    Ok(())
}

#[laravel::test]
async fn legacy_event_forms_create_update_and_delete_with_permissions(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "General Affair" {
        full_name: "QA Legacy Event Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Legacy Event Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let fields = [
        ("nama_event", "QA Legacy Event"),
        ("tanggal_event", "2026-12-20"),
        ("lokasi", "Ruang QA"),
        ("keterangan", "Pelatihan"),
        ("is_active", "on"),
    ];
    app.post("/dashboard/event_action.php")
        .form(fields)
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post("/dashboard/event_action.php")
        .form(fields)
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/events");
    let id: i32 = db::query!("SELECT id FROM events WHERE nama_event='QA Legacy Event'")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    let id_string = id.to_string();
    app.post("/dashboard/event_action.php")
        .form([
            ("event_id", id_string.as_str()),
            ("nama_event", "QA Updated Event"),
            ("tanggal_event", "2026-12-21"),
        ])
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/events");
    app.assert_database_has("events", json!({"id":id,"nama_event":"QA Updated Event","is_active":0}))
        .await;
    app.post("/dashboard/event_delete.php")
        .form([("event_id", id_string.as_str())])
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post("/dashboard/event_delete.php")
        .form([("event_id", id_string.as_str())])
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/events");
    assert!(
        db::query!("SELECT id FROM events WHERE id={id}")
            .select_one()
            .await?
            .is_none()
    );
    Ok(())
}

#[laravel::test]
async fn event_management_orders_by_creation_time(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "General Affair" {
        full_name: "QA Event Ordering",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let recent = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,created_at) VALUES ('Recently created','2026-12-20','2026-12-17 10:00:00+07') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let recent_id: i32 = recent.try_get("id")?;
    db::query!(
        "INSERT INTO events (nama_event,tanggal_event,created_at) VALUES ('Older creation','2027-01-20','2026-12-16 10:00:00+07')"
    )
    .statement()
    .await?;
    app.get("/dashboard/events")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("events.0.id", recent_id);
    Ok(())
}

#[laravel::test]
async fn event_management_and_participant_access_follow_source_roles(app: Application) -> laravel::Result<()> {
    let event = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('Access QA','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let event_id: i32 = event.try_get("id")?;
    let mut users = Vec::new();
    for (name, role, division, unit, position) in [
        (
            "Event QA Probation",
            "Probation Manager",
            "General Affair",
            "roxwood",
            "",
        ),
        ("Event QA Medic", "Manager", "Medis", "roxwood", "Paramedic"),
        ("Event QA Alta", "Director", "Medis", "alta", "Paramedic"),
        ("Event QA HR", "Interviewer & Trainer", "Human Resource", "roxwood", ""),
        ("Event QA Staff", "Staff", "General Affair", "roxwood", ""),
    ] {
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: role,
            unit_code: unit
        })
        .await?;
        db::query!("UPDATE user_rh SET division={division},position={position} WHERE id={user.id}")
            .statement()
            .await?;
        users.push(user);
    }
    app.get("/dashboard/events").acting_as(&users[0]).await.assert_ok();
    app.get("/dashboard/events")
        .acting_as(&users[1])
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&format!("/dashboard/events/{event_id}/participants"))
        .acting_as(&users[1])
        .await
        .assert_ok();
    app.get(&format!("/dashboard/events/{event_id}/participants"))
        .acting_as(&users[3])
        .await
        .assert_ok();
    app.get("/dashboard/events")
        .acting_as(&users[3])
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    for user in [&users[2], &users[4]] {
        app.get(&format!("/dashboard/events/{event_id}/participants"))
            .acting_as(user)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
        app.get("/dashboard/events")
            .acting_as(user)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn event_groups_prioritize_distinct_batches_and_registration_reasons(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "General Affair" {
        full_name: "QA Event Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let event = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('Batch QA','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let event_id: i32 = event.try_get("id")?;
    let mut first = None;
    for (name, batch) in [("QA A", 1), ("QA B", 1), ("QA C", 2), ("QA D", 2)] {
        let member = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "qa-unit"
        })
        .await?;
        let member_id = member.id as i32;
        first.get_or_insert(member_id);
        db::query!("UPDATE user_rh SET batch={batch} WHERE id={member_id}")
            .statement()
            .await?;
        db::query!("INSERT INTO event_participants (event_id,user_id) VALUES ({event_id},{member_id})")
            .statement()
            .await?;
    }
    let first = first.unwrap();
    db::query!("INSERT INTO event_registration_history (event_id,user_id,action,reason) VALUES ({event_id},{first},'registered','Registration reason'),({event_id},{first},'cancelled','Cancellation reason')")
        .statement().await?;
    app.get(&format!("/dashboard/events/{event_id}/participants"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("participants.0.reason", "Registration reason");
    app.post(&format!("/dashboard/events/{event_id}/groups"))
        .acting_as(&manager)
        .json(json!({"size":2,"male":0,"female":0,"replace":false}))
        .await
        .assert_redirect();
    let groups = db::query!("SELECT count(DISTINCT u.batch) AS batches FROM event_groups g JOIN event_group_members m ON m.event_group_id=g.id JOIN user_rh u ON u.id=m.user_id WHERE g.event_id={event_id} GROUP BY g.id")
        .select().await?;
    assert_eq!(groups.len(), 2);
    for group in groups {
        assert_eq!(group.try_get::<i64>("batches")?, 2);
    }
    Ok(())
}

#[laravel::test]
async fn events_manage_participants_and_delete_related_data(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "General Affair" {
        full_name: "Event QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Event QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let data = json!({ "name": "QA Event", "date": "2026-12-20", "location": "Hospital",
        "description": "QA", "active": true });
    app.post("/dashboard/events")
        .acting_as(&staff)
        .json(data.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/events")
        .acting_as(&manager)
        .json(data.clone())
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM events WHERE nama_event = 'QA Event'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let user = staff.id as i32;
    db::query!("INSERT INTO event_participants (event_id,user_id) VALUES ({id},{user})")
        .statement()
        .await?;
    let group = db::query!("INSERT INTO event_groups (event_id,group_name) VALUES ({id},'QA') RETURNING id")
        .select_one()
        .await?
        .unwrap();
    let group_id: i32 = group.try_get("id")?;
    db::query!("INSERT INTO event_group_members (event_group_id,user_id) VALUES ({group_id},{user})")
        .statement()
        .await?;
    let cancelled_user = manager.id as i32;
    db::query!("INSERT INTO event_registration_history (event_id,user_id,action,reason) VALUES ({id},{cancelled_user},'cancelled','QA cancellation')")
        .statement().await?;
    app.get(&format!("/dashboard/events/{id}/participants"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("EventParticipants")
        .equals("participants.0.name", "Event QA Staff")
        .equals("cancelled.0.reason", "QA cancellation");
    let group_form = json!({ "size": 2, "male": 0, "female": 0, "replace": false });
    app.post(&format!("/dashboard/events/{id}/groups"))
        .acting_as(&manager)
        .json(group_form.clone())
        .await
        .assert_status(422);
    let mut replace = group_form;
    replace["replace"] = json!(true);
    app.post(&format!("/dashboard/events/{id}/groups"))
        .acting_as(&manager)
        .json(replace)
        .await
        .assert_redirect();
    app.get(&format!("/dashboard/events/{id}/participants"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("groups.0.members.0.name", "Event QA Staff");
    let mut update = data;
    update["active"] = json!(false);
    app.post(&format!("/dashboard/events/{id}/update"))
        .acting_as(&manager)
        .json(update)
        .await
        .assert_redirect();
    app.post(&format!("/dashboard/events/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    let remaining = db::query!("SELECT id FROM event_group_members WHERE event_group_id = {group_id}")
        .select_one()
        .await?;
    assert!(remaining.is_none());
    Ok(())
}

#[laravel::test]
async fn event_group_gender_targets_use_source_labels(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "General Affair" {
        full_name: "Event Gender Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let event = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('Gender QA','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    for (name, gender) in [
        ("Source Woman", Some("Perempuan")),
        ("Source Man", Some("Laki-laki")),
        ("Unknown Gender", None),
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
        db::query!("UPDATE user_rh SET jenis_kelamin={gender} WHERE id={user.id}")
            .statement()
            .await?;
        db::query!("INSERT INTO event_participants (event_id,user_id) VALUES ({event},{user.id})")
            .statement()
            .await?;
    }
    app.post(&format!("/dashboard/events/{event}/groups"))
        .acting_as(&manager)
        .json(json!({"size":2,"male":1,"female":1,"replace":false}))
        .await
        .assert_redirect();
    let paired = db::query!(
        "SELECT count(*) AS total FROM event_groups g JOIN event_group_members m ON m.event_group_id=g.id
         JOIN user_rh u ON u.id=m.user_id WHERE g.event_id={event}
         AND g.id IN (SELECT m2.event_group_id FROM event_group_members m2 JOIN user_rh u2 ON u2.id=m2.user_id
           WHERE u2.full_name='Source Woman')
         AND u.full_name='Source Man'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("total")?;
    assert_eq!(paired, 1);
    Ok(())
}

#[laravel::test]
async fn human_resource_interviewer_can_manage_participant_groups_only(app: Application) -> laravel::Result<()> {
    let interviewer = create!(UserRh in "General Affair" {
        full_name: "QA Event Interviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={interviewer.id}")
        .statement()
        .await?;
    let staff = create!(UserRh {
        full_name: "QA Event Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('QA HR Event','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!("INSERT INTO event_participants (event_id,user_id) VALUES ({id},{staff.id})")
        .statement()
        .await?;
    let participants = format!("/dashboard/events/{id}/participants");
    app.get(&participants)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&participants)
        .acting_as(&interviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("participants.0.name", "QA Event Staff");
    app.get("/dashboard/events")
        .acting_as(&interviewer)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post(format!("/dashboard/events/{id}/groups"))
        .acting_as(&interviewer)
        .json(json!({"size":2,"male":0,"female":0,"replace":false}))
        .await
        .assert_redirect();
    app.get(&participants)
        .acting_as(&interviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("groups.0.members.0.name", "QA Event Staff");
    Ok(())
}
