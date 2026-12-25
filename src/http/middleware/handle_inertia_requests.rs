use laravel::db;
use laravel::inertia::{self, Props, props};
use laravel::prelude::OrAbort;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::UserRh;

pub struct HandleInertiaRequests;

#[derive(Serialize)]
struct CurrentAccount {
    photo_url: Option<String>,
    id: u64,
    name: String,
    role: String,
    unit: Option<String>,
    can_manage_music: bool,
}

#[derive(Serialize, Default)]
struct NavigationAccess {
    division: Option<&'static str>,
    hidden: Vec<&'static str>,
}

pub(crate) async fn hidden_menu_ids(user: &UserRh) -> laravel::Result<Vec<&'static str>> {
    Ok(navigation_access(user).await?.hidden)
}

async fn navigation_access(user: &UserRh) -> laravel::Result<NavigationAccess> {
    let id = user.id as i32;
    let row = db::query!(r#"SELECT division, position, unit_code, can_view_all_units,
      EXISTS(SELECT 1 FROM events WHERE is_active=1) AS event_active,
      GREATEST(0,COALESCE((SELECT SUM(total_points) FROM disciplinary_cases WHERE subject_user_id={id}),0)
        -COALESCE((SELECT SUM(reduction_points) FROM disciplinary_point_reductions WHERE subject_user_id={id}),0))::bigint AS points,
      (SELECT to_jsonb(g)::text FROM forensic_private_access_grants g WHERE medic_user_id={id} LIMIT 1) AS grant_data
      FROM user_rh WHERE id={id}"#).select_one().await?.or_abort(403)?;
    let division = row.try_get::<Option<String>>("division")?.unwrap_or_default();
    let position = row
        .try_get::<Option<String>>("position")?
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let access = super::dashboard_access::Access::new(user, &division, &position);
    let trainee = matches!(position.as_str(), "trainee" | "training");
    let division = if division.trim().is_empty() && trainee {
        "medis".to_owned()
    } else {
        normalize_division(&division)
    };
    let role = normalize_role(&user.role);
    let role = role.as_str();
    let programmer = user.is_programmer_roxwood();
    let staff = role == "staff";
    let mut hidden = Vec::new();
    let mut hide = |ids: &[&'static str]| hidden.extend_from_slice(ids);
    if !row.try_get::<bool>("event_active")? {
        hide(&["event-registration"]);
    }
    if division != "medis" || row.try_get::<i64>("points")? == 0 {
        hide(&["reduction-requests"]);
    }
    if staff {
        hide(&[
            "medical-documents",
            "pharmacy-billing-audit",
            "training-groups",
            "announcements",
        ]);
    }
    let forensic = programmer || can_access(&division, "forensic");
    if !matches!(
        division.as_str(),
        "medis"
            | "executive"
            | "secretary"
            | "human capital"
            | "human resource"
            | "disciplinary committee"
            | "general affair"
            | "medical affair"
            | "forensic"
    ) {
        hide(&[
            "letter-registry",
            "secretary-files",
            "secretary-visits",
            "secretary-coordination",
            "secretary-confidential",
        ]);
    }
    if !programmer && division != "executive" {
        hide(&["medical-center-monitoring"]);
    }
    if !programmer {
        hide(&[
            "deployment-monitoring",
            "storage-audit",
            "database-tools",
            "roxy-monitoring",
            "ai-usage",
            "ai-settings",
            "api-controls",
        ]);
    }
    if !programmer && !user.full_name.trim().eq_ignore_ascii_case("programmer alta") {
        hide(&["ocr-api-status"]);
    }
    let grant: serde_json::Value = row
        .try_get::<Option<String>>("grant_data")?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let granted = |key: &str| {
        grant
            .get(key)
            .is_some_and(|v| v.as_i64() == Some(1) || v.as_bool() == Some(true))
    };
    if !(forensic
        || programmer
        || division == "executive"
        || role == "director"
        || role == "vice director"
        || (division == "forensic" && role == "head manager"))
    {
        if !granted("can_view_forensic_medics") {
            hide(&["forensic-medics"]);
        }
        if !["can_view_all", "can_view_own", "can_create", "can_edit", "can_delete"]
            .iter()
            .any(|k| granted(k))
        {
            hide(&["forensic-medical"]);
        }
        for (prefix, menu) in [
            ("patients", "forensic-patients"),
            ("visum", "forensic-visum"),
            ("archive", "forensic-archive"),
        ] {
            if !["view_all", "view_own", "create", "edit", "delete"]
                .iter()
                .any(|suffix| granted(&format!("{prefix}_{suffix}")))
            {
                hide(&[menu]);
            }
        }
    }
    if !forensic
        || !(programmer
            || division == "executive"
            || role == "director"
            || role == "vice director"
            || (division == "forensic" && role == "head manager"))
    {
        hide(&["forensic-access"]);
    }
    if trainee {
        hide(&[
            "pharmacy-summary",
            "consumers",
            "medical-ranking",
            "web-work-hours",
            "salaries",
            "pharmacy-packages",
            "police-partnership-recap",
        ]);
    }
    if matches!(
        division.as_str(),
        "medis"
            | "executive"
            | "secretary"
            | "human capital"
            | "human resource"
            | "disciplinary committee"
            | "general affair"
            | "medical affair"
            | "forensic"
    ) {
        hidden.retain(|id| {
            ![
                "letter-registry",
                "secretary-files",
                "secretary-visits",
                "secretary-coordination",
                "secretary-confidential",
            ]
            .contains(id)
        });
    }
    for page in [
        "user-management",
        "user-validations",
        "leave-monitoring",
        "leave-history",
        "recruitment-candidates",
        "assistant-manager-candidates",
        "letter-monitoring",
        "disciplinary-indications",
        "disciplinary-cases",
        "warning-letters",
        "reduction-reviews",
        "missing-profiles",
        "reduction-settings",
        "cooperation-settings",
        "cooperation-history",
        "events",
        "restaurant-settings",
        "heli-certificates",
        "consumer-blacklist",
        "specialist-medics",
        "specialist-operations",
        "specialist-training",
        "specialist-assessments",
        "specialist-authorizations",
        "promotion-reviews",
        "promotion-requirements",
        "medical-center-monitoring",
        "document-management",
        "announcements",
        "roxy-knowledge",
        "roxy-corrections",
        "police-partnership-recap",
        "medical-regulations",
        "pharmacy-packages",
        "pharmacy-billing-audit",
        "training-groups",
        "medical-documents",
        "restaurant-consumptions",
        "reimbursements",
        "medical-records",
        "medical-services",
        "plastic-surgeries",
        "attendance-report",
        "web-work-hours",
        "salaries",
        "leave-requests",
    ] {
        if !access.permits(page) && !hidden.contains(&page) {
            hidden.push(page);
        }
    }
    let division = crate::http::handlers::secretary_records::resolved_division(&division, &position);
    Ok(NavigationAccess { hidden, division })
}

pub(crate) fn normalize_division(value: &str) -> String {
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match value.as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "medis",
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "executive",
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "secretary",
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => "human capital",
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "human resource"
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "disciplinary committee",
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "general affair"
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "medical affair",
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "forensic",
        other => other,
    }
    .to_owned()
}

#[cfg(test)]
mod division_tests {
    use super::normalize_division;

    #[test]
    fn normalizes_legacy_division_spellings() {
        for (input, expected) in [
            (" Deivisi Disiplin Committe ", "disciplinary committee"),
            ("Devisi Disiplin Committe", "disciplinary committee"),
            ("Division Specialist Medical Authority", "medical affair"),
            ("Divisi Sekertaris", "secretary"),
            ("Division Medis", "medis"),
            ("Division Unknown", "division unknown"),
        ] {
            assert_eq!(normalize_division(input), expected);
        }
    }
}

pub(crate) fn normalize_role(value: &str) -> String {
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match value.as_str() {
        "probation_manager" => "probation manager",
        "staff manager" | "assistant manager" => "assisten manager",
        "manager" => "head manager",
        "interviewer and trainer" | "interviewer trainer" | "i&t" | "i & t" | "it" => "interviewer & trainer",
        other => other,
    }
    .to_owned()
}

pub(crate) fn can_access(division: &str, target: &str) -> bool {
    matches!(division, "executive" | "secretary")
        || division == target
        || (division == "human capital" && matches!(target, "human resource" | "disciplinary committee"))
        || (division == "forensic" && target == "medical affair")
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<UserRh> = request.user().await?;
        let navigation_access = if let Some(ref user) = user {
            navigation_access(user).await?
        } else {
            NavigationAccess::default()
        };
        let inbox = if let Some(ref user) = user {
            Some(crate::http::handlers::notifications::snapshot(user).await?)
        } else {
            None
        };

        let celebrations = if let Some(user) = user.as_ref() {
            Some(crate::http::handlers::celebrations::visible(user).await?)
        } else {
            None
        };

        let announcements = if let Some(user) = user.as_ref() {
            crate::http::handlers::announcements::resolve_for_display(user, request.session()?).await?
        } else {
            Vec::new()
        };

        let active_unit = if let Some(user) = user.as_ref() {
            let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, request.session()?, false).await?;
            Some(crate::http::unit_scope::normalize_unit(&unit))
        } else {
            None
        };

        Ok(props! {
            hospital => crate::http::unit_scope::hospital(),
            can_switch_hospital => user.as_ref().is_some_and(UserRh::is_programmer_roxwood),
            active_unit => active_unit,
            navigation_access => navigation_access,
            name => laravel::config().app.name.clone(),
            current_account => user.as_ref().map(|u| CurrentAccount {
                photo_url: u.profile_photo.as_deref().and_then(|p| p.rsplit('/').next()).map(|v| format!("/dashboard/account-settings/photo?v={v}")),
                id: u.id, name: u.full_name.clone(), role: u.role.clone(), unit: u.unit_code.clone(),
                can_manage_music: crate::http::handlers::shared_music::can_manage(u)
            }),
            logout_csrf => if user.is_some() { Some(laravel::session::csrf_token()?) } else { None },
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            auth_error => request.session().ok().and_then(|session| session.get::<String>("auth_error")),
            notifications => inbox.as_ref().map(|inbox| &inbox.items).cloned().unwrap_or_default(),
            push_public_key => user.as_ref().and_then(|_| crate::http::handlers::web_push::public_key()),
            notification_unread => inbox.as_ref().map(|inbox| inbox.unread).unwrap_or_default(),
            active_announcements => announcements,
            celebrations => celebrations,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
