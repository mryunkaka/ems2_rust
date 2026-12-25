use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;
use std::collections::HashMap;

use crate::models::UserRh;

const TRANSITIONS: [(&str, &str); 4] = [
    ("trainee", "paramedic"),
    ("paramedic", "co_asst"),
    ("co_asst", "general_practitioner"),
    ("general_practitioner", "specialist"),
];

#[laravel::input]
#[validate(authenticated)]
pub struct RequirementsInput {
    #[validate(required, min_items(4), max_items(4))]
    requirements: Vec<RequirementInput>,
}

#[laravel::input]
pub struct RequirementInput {
    from_position: String,
    to_position: String,
    #[validate(min_value(0), max_value(100000))]
    min_days_since_join: Option<i32>,
    #[validate(min_value(0), max_value(100000))]
    min_operations: Option<i32>,
    #[validate(min_value(0), max_value(100000))]
    min_operations_minor: Option<i32>,
    #[validate(min_value(0), max_value(100000))]
    min_operations_major: Option<i32>,
    #[validate(one_of("minor", "major"))]
    operation_type: Option<String>,
    #[validate(one_of("assistant", "dpjp"))]
    operation_role: Option<String>,
    dpjp_minor: bool,
    dpjp_major: bool,
    #[validate(
        max_items(3),
        each(one_of(
            "sertifikat_medical_class",
            "sertifikat_operasi_minor",
            "sertifikat_operasi_plastik_basic"
        ))
    )]
    required_documents: Vec<String>,
    #[validate(max_length(2000))]
    notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyRequirementsInput {
    req: HashMap<String, LegacyRequirement>,
}

#[laravel::input]
pub struct LegacyRequirement {
    #[validate(min_value(0), max_value(100000))]
    min_days_since_join: Option<i32>,
    #[validate(min_value(0), max_value(100000))]
    min_operations: Option<i32>,
    #[validate(min_value(0), max_value(100000))]
    min_operations_minor: Option<i32>,
    #[validate(min_value(0), max_value(100000))]
    min_operations_major: Option<i32>,
    dpjp_minor: Option<String>,
    dpjp_major: Option<String>,
    #[validate(one_of("minor", "major"))]
    operation_type: Option<String>,
    #[validate(one_of("assistant", "dpjp"))]
    operation_role: Option<String>,
    #[serde(default)]
    required_documents: Vec<String>,
    #[validate(max_length(2000))]
    notes: Option<String>,
}

pub async fn legacy_update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyRequirementsInput>,
) -> laravel::Result<Redirect> {
    if !can_edit_requirements(&user) {
        laravel::abort!(403);
    }
    let mut requirements = Vec::new();
    for (from, to) in TRANSITIONS {
        if let Some(item) = form.req.get(&format!("{from}:{to}")) {
            if item.required_documents.iter().any(|doc| {
                !matches!(
                    doc.as_str(),
                    "sertifikat_medical_class" | "sertifikat_operasi_minor" | "sertifikat_operasi_plastik_basic"
                )
            }) {
                invalid!(req => "Dokumen persyaratan tidak valid.");
            }
            requirements.push(RequirementInput {
                from_position: from.into(),
                to_position: to.into(),
                min_days_since_join: item.min_days_since_join,
                min_operations: item.min_operations,
                min_operations_minor: item.min_operations_minor,
                min_operations_major: item.min_operations_major,
                operation_type: item.operation_type.clone(),
                operation_role: item.operation_role.clone(),
                dpjp_minor: item.dpjp_minor.is_some(),
                dpjp_major: item.dpjp_major.is_some(),
                required_documents: item.required_documents.clone(),
                notes: item.notes.clone(),
            });
        }
    }
    if requirements.is_empty() {
        invalid!(req => "Jalur jabatan tidak valid.");
    }
    save_requirements(&user, requirements).await
}

#[derive(Serialize)]
struct Requirement {
    from_position: String,
    to_position: String,
    min_days_since_join: Option<i32>,
    min_operations: Option<i32>,
    min_operations_minor: Option<i32>,
    min_operations_major: Option<i32>,
    operation_type: Option<String>,
    operation_role: Option<String>,
    dpjp_minor: bool,
    dpjp_major: bool,
    required_documents: Vec<String>,
    notes: Option<String>,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_edit_requirements(&user) {
        laravel::abort!(403);
    }
    let rows = db::query!(
        r#"SELECT from_position, to_position, min_days_since_join, min_operations, min_operations_minor,
           min_operations_major, COALESCE(dpjp_minor, 0)::smallint AS dpjp_minor,
           COALESCE(dpjp_major, 0)::smallint AS dpjp_major, required_documents, notes, operation_type, operation_role
           FROM position_promotion_requirements WHERE is_active=1"#
    )
    .select()
    .await?;
    let mut requirements = Vec::new();
    for (from, to) in TRANSITIONS {
        let mut requirement = Requirement {
            from_position: from.to_owned(),
            to_position: to.to_owned(),
            min_days_since_join: None,
            min_operations: None,
            operation_type: None,
            operation_role: None,
            min_operations_minor: None,
            min_operations_major: None,
            dpjp_minor: false,
            dpjp_major: false,
            required_documents: Vec::new(),
            notes: None,
        };
        for row in &rows {
            let row_from: String = row.try_get("from_position")?;
            let row_to: String = row.try_get("to_position")?;
            if row_from != from || row_to != to {
                continue;
            }
            let minor: i16 = row.try_get("dpjp_minor")?;
            let major: i16 = row.try_get("dpjp_major")?;
            let docs: Option<String> = row.try_get("required_documents")?;
            requirement.min_days_since_join = row.try_get("min_days_since_join")?;
            requirement.min_operations = row.try_get("min_operations")?;
            requirement.operation_type = row.try_get("operation_type")?;
            requirement.operation_role = row.try_get("operation_role")?;
            requirement.min_operations_minor = row.try_get("min_operations_minor")?;
            requirement.min_operations_major = row.try_get("min_operations_major")?;
            requirement.dpjp_minor = minor != 0;
            requirement.dpjp_major = major != 0;
            requirement.required_documents = docs
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            requirement.notes = row.try_get("notes")?;
            break;
        }
        requirements.push(requirement);
    }
    Ok(inertia::render(
        "PromotionRequirements",
        props! { requirements, can_manage => can_edit_requirements(&user) },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<RequirementsInput>,
) -> laravel::Result<Redirect> {
    if !can_edit_requirements(&user) {
        laravel::abort!(403);
    }
    for (from, to) in TRANSITIONS {
        if form
            .requirements
            .iter()
            .filter(|r| r.from_position == from && r.to_position == to)
            .count()
            != 1
        {
            invalid!(requirements => "Tahapan jabatan tidak valid.");
        }
    }
    save_requirements(&user, form.requirements).await
}

async fn save_requirements(user: &UserRh, requirements: Vec<RequirementInput>) -> laravel::Result<Redirect> {
    let actor = user.id as i64;
    db::transaction(async |tx| {
        for requirement in requirements {
            let docs = if requirement.required_documents.is_empty() { None }
                else { Some(requirement.required_documents.join(",")) };
            let minor: i16 = if requirement.dpjp_minor { 1 } else { 0 };
            let major: i16 = if requirement.dpjp_major { 1 } else { 0 };
            db::query!(tx, r#"INSERT INTO position_promotion_requirements
                (from_position, to_position, min_days_since_join, min_operations, min_operations_minor, min_operations_major,
                 dpjp_minor, dpjp_major, required_documents, notes, operation_type, operation_role, is_active, updated_by, updated_at)
                VALUES ({requirement.from_position}, {requirement.to_position}, {requirement.min_days_since_join},
                 {requirement.min_operations}, {requirement.min_operations_minor}, {requirement.min_operations_major}, {minor}, {major},
                 {docs}, {requirement.notes}, {requirement.operation_type}, {requirement.operation_role}, 1, {actor}, CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
                ON CONFLICT (from_position, to_position) DO UPDATE SET
                 is_active = 1, min_operations = EXCLUDED.min_operations,
                 operation_type = EXCLUDED.operation_type, operation_role = EXCLUDED.operation_role,
                 min_days_since_join = EXCLUDED.min_days_since_join,
                 min_operations_minor = EXCLUDED.min_operations_minor, min_operations_major = EXCLUDED.min_operations_major,
                 dpjp_minor = EXCLUDED.dpjp_minor, dpjp_major = EXCLUDED.dpjp_major,
                 required_documents = EXCLUDED.required_documents, notes = EXCLUDED.notes,
                 updated_by = EXCLUDED.updated_by, updated_at = EXCLUDED.updated_at"#).statement().await?;
        }
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/promotion-requirements").with("status", "Persyaratan jabatan berhasil disimpan."))
}

fn can_edit_requirements(user: &UserRh) -> bool {
    !user.role.trim().is_empty() && !user.role.trim().eq_ignore_ascii_case("staff")
}

pub fn can_manage(user: &UserRh) -> bool {
    crate::http::middleware::dashboard_access::manager_plus(&user.role)
}
