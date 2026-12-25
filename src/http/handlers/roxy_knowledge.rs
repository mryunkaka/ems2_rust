use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::normalize_role;
use crate::models::UserRh;

#[derive(Serialize)]
struct Article {
    id: i32,
    category: Option<String>,
    title: String,
    content: String,
    tags: Option<String>,
    author: Option<String>,
    updated: Option<String>,
}

#[laravel::query]
pub struct KnowledgeQuery {
    edit: Option<i32>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<KnowledgeQuery>,
) -> laravel::Result<Page> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let articles=db::query!("SELECT id,category,title,content,tags,created_by_name_snapshot,updated_at::text AS updated FROM bot_knowledge_base WHERE lower(unit_code)=lower({unit}) ORDER BY updated_at DESC,id DESC")
        .select().await?.into_iter().map(|r| -> laravel::Result<Article> {
            Ok(Article{id:r.try_get("id")?,category:r.try_get("category")?,title:r.try_get("title")?,content:r.try_get("content")?,
                tags:r.try_get("tags")?,author:r.try_get("created_by_name_snapshot")?,updated:r.try_get("updated")?})
        }).collect::<laravel::Result<Vec<_>>>()?;
    let edit = query.edit.filter(|id| articles.iter().any(|article| article.id == *id));
    Ok(inertia::render("RoxyKnowledge", props! {articles, edit}))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ArticleInput {
    #[validate(max_length(100))]
    category: Option<String>,
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    tags: Option<String>,
    #[validate(required, min_length(30), max_length(100000))]
    content: String,
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ArticleInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, form).await
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ArticleInput>,
) -> laravel::Result<Redirect> {
    save(&user, Some(id), form).await
}

async fn save(user: &UserRh, id: Option<i32>, form: ArticleInput) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    if let Some(id) = id {
        let changed = db::query!("UPDATE bot_knowledge_base SET category={form.category},title={form.title},content={form.content},tags={form.tags},updated_at=CURRENT_TIMESTAMP WHERE id={id} AND lower(unit_code)=lower({unit}) RETURNING id").select_one().await?;
        if changed.is_none() {
            laravel::abort!(404);
        }
    } else {
        db::query!("INSERT INTO bot_knowledge_base (unit_code,category,title,content,tags,created_by,created_by_name_snapshot) VALUES ({unit},{form.category},{form.title},{form.content},{form.tags},{user.id}::bigint,{user.full_name})").statement().await?;
    }
    Ok(Redirect::to("/dashboard/roxy-knowledge").with(
        "status",
        if id.is_some() {
            "Artikel diperbarui."
        } else {
            "Artikel disimpan."
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyArticle {
    action: Option<String>,
    id: Option<i32>,
    category: Option<String>,
    title: Option<String>,
    tags: Option<String>,
    content: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyArticle>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let id = form.id.filter(|id| *id > 0);
    match form.action.as_deref().unwrap_or("save") {
        "delete" => {
            let Some(id) = id else {
                invalid!(id => "Artikel tidak valid.");
            };
            delete(&user, id).await
        }
        "save" => {
            let title = form.title.unwrap_or_default().trim().to_owned();
            let content = form.content.unwrap_or_default().trim().to_owned();
            let category = form.category.map(|v| v.trim().to_owned());
            let tags = form.tags.map(|v| v.trim().to_owned());
            if title.is_empty()
                || title.chars().count() > 255
                || content.chars().count() < 30
                || content.chars().count() > 100000
                || category.as_ref().is_some_and(|v| v.chars().count() > 100)
                || tags.as_ref().is_some_and(|v| v.chars().count() > 255)
            {
                invalid!(title => "Judul, kategori, tag, atau isi artikel tidak valid.");
            }
            save(
                &user,
                id,
                ArticleInput {
                    category,
                    title,
                    tags,
                    content,
                },
            )
            .await
        }
        _ => {
            invalid!(action => "Aksi artikel tidak valid.");
        }
    }
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Redirect> {
    delete(&user, id).await
}

async fn delete(user: &UserRh, id: i32) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let changed =
        db::query!("DELETE FROM bot_knowledge_base WHERE id={id} AND lower(unit_code)=lower({unit}) RETURNING id")
            .select_one()
            .await?;
    if changed.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/roxy-knowledge").with("status", "Artikel dihapus."))
}

pub(super) fn can_manage(user: &UserRh) -> bool {
    matches!(
        normalize_role(&user.role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}
