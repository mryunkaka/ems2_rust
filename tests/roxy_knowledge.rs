use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_knowledge_edit_links_open_only_articles_from_the_current_unit(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let manager = create!(UserRh {
        full_name: "Knowledge Link QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let article = db::query!("INSERT INTO bot_knowledge_base (unit_code,category,title,content) VALUES ('roxwood','QA','Link QA','Synthetic article content for link testing.') RETURNING id")
        .select_one().await?.unwrap();
    let id: i32 = article.try_get("id")?;
    let other = db::query!("INSERT INTO bot_knowledge_base (unit_code,category,title,content) VALUES ('alta','QA','Other link QA','Synthetic article content for link testing.') RETURNING id")
        .select_one().await?.unwrap();
    let other_id: i32 = other.try_get("id")?;
    app.get(&format!("/dashboard/ai_assistant_knowledge.php?edit={id}"))
        .acting_as(&manager)
        .await
        .assert_redirect_to(&format!("/dashboard/roxy-knowledge?edit={id}"));
    app.get(&format!("/dashboard/roxy-knowledge?edit={id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("RoxyKnowledge")
        .equals("edit", id);
    app.get(&format!("/dashboard/roxy-knowledge?edit={other_id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("edit", serde_json::Value::Null);
    app.get("/dashboard/ai_assistant_knowledge.php?edit=-1")
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/roxy-knowledge");
    Ok(())
}

#[laravel::test]
async fn legacy_knowledge_forms_save_update_delete_with_unit_access(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let manager = create!(UserRh {
        full_name: "Knowledge QA Manager",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Knowledge QA Other",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Knowledge QA Staff",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/ai_assistant_knowledge.php";
    let article = json!({"action":"save","id":0,"title":"QA article","category":"QA",
        "tags":"test","content":"Synthetic knowledge content for integration testing."});
    app.post(path)
        .acting_as(&staff)
        .json(article.clone())
        .await
        .assert_forbidden();
    app.post(path).acting_as(&manager).json(article).await.assert_redirect();
    let id: i32 = db::query!("SELECT id FROM bot_knowledge_base WHERE title='QA article' AND unit_code='roxwood'")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    let update = json!({"action":"save","id":id,"title":"QA updated",
        "content":"Updated synthetic knowledge content for integration testing."});
    app.post(path)
        .acting_as(&other)
        .json(update.clone())
        .await
        .assert_status(404);
    app.post(path).acting_as(&manager).json(update).await.assert_redirect();
    app.assert_database_has("bot_knowledge_base", json!({"id":id,"title":"QA updated"}))
        .await;
    app.post(path)
        .acting_as(&other)
        .json(json!({"action":"delete","id":id}))
        .await
        .assert_status(404);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete","id":id}))
        .await
        .assert_redirect();
    Ok(())
}
