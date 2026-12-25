use super::{can_access, normalize_division, normalize_position, normalize_role};
use crate::http::handlers::legacy_dashboard::PAGES;
use crate::models::UserRh;
use laravel::{db, prelude::OrAbort};

pub(crate) fn manager_plus(role: &str) -> bool {
    matches!(
        normalize_role(role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

pub(crate) struct Access {
    division: String,
    role: String,
    programmer: bool,
    position: String,
}

impl Access {
    pub(crate) fn new(user: &UserRh, division: &str, position: &str) -> Self {
        let position = normalize_position(position);
        let division = if division.trim().is_empty() && position == "trainee" {
            "medis".into()
        } else {
            normalize_division(division)
        };
        Self {
            division,
            position,
            role: normalize_role(&user.role),
            programmer: user.is_programmer_roxwood(),
        }
    }

    pub(crate) async fn load(user: &UserRh) -> laravel::Result<Self> {
        let row = db::query!("SELECT coalesce(division,'') AS division,coalesce(position,'') AS position FROM user_rh WHERE id={user.id}::bigint")
            .select_one().await?.or_abort(403)?;
        Ok(Self::new(
            user,
            &row.try_get::<String>("division")?,
            &row.try_get::<String>("position")?,
        ))
    }

    pub(crate) fn permits(&self, page: &str) -> bool {
        if self.programmer {
            return true;
        }
        let division = self.division.as_str();
        let manager = manager_plus(&self.role);
        let management_division = matches!(
            division,
            "executive"
                | "secretary"
                | "human resource"
                | "human capital"
                | "disciplinary committee"
                | "general affair"
                | "medical affair"
                | "forensic"
        );
        let management = manager && management_division;
        let interviewer = division == "human resource" && self.role == "interviewer & trainer";
        let medical = division == "medis";
        let trainer = self.role == "interviewer & trainer";
        let administrative_role = manager || (trainer && !interviewer && management_division);
        let hr = can_access(division, "human resource") && !interviewer;
        let general = can_access(division, "general affair");
        let medical_affair = can_access(division, "medical affair");
        let committee = can_access(division, "disciplinary committee");
        if self.position == "trainee"
            && matches!(
                page,
                "pharmacy-summary"
                    | "consumers"
                    | "medical-ranking"
                    | "web-work-hours"
                    | "salaries"
                    | "payroll-summary"
                    | "pharmacy-packages"
                    | "police-partnership-recap"
            )
        {
            return false;
        }
        match page {
            "user-management" | "user-validations" => administrative_role && hr,
            "leave-monitoring" => manager && hr,
            "leave-history" => hr,
            "recruitment-candidates" => interviewer || self.permits("assistant-manager-candidates"),
            "assistant-manager-candidates" | "recruitment-management" | "recruitment-chat" => management,
            "letter-monitoring" => !medical && !interviewer && !division.is_empty(),
            "disciplinary-indications" | "disciplinary-cases" | "warning-letters" => committee,
            "reduction-reviews" | "missing-profiles" => committee,
            "reduction-settings" => manager && division == "disciplinary committee",
            "cooperation-settings" | "cooperation-history" => manager && division == "general affair",
            "events" | "restaurant-settings" => administrative_role && general,
            "heli-certificates" => general,
            "consumer-blacklist" => administrative_role && general,
            "specialist-medics"
            | "specialist-operations"
            | "specialist-training"
            | "specialist-assessments"
            | "specialist-authorizations" => medical_affair,
            "promotion-reviews" | "promotion-requirements" => (manager || trainer) && medical_affair,
            "medical-center-monitoring" => division == "executive",
            "document-management"
            | "announcements"
            | "roxy-knowledge"
            | "roxy-corrections"
            | "police-partnership-recap" => manager,
            "medical-regulations" | "pharmacy-packages" => manager && !medical,
            "ems-regulations" => manager && !medical,
            "pharmacy-billing-audit" | "training-groups" => manager || trainer,
            "medical-documents" => manager || trainer,
            "restaurant-consumptions" | "reimbursements" => true,
            "medical-records"
            | "medical-center-records"
            | "medical-services"
            | "plastic-surgeries"
            | "attendance-report"
            | "web-work-hours"
            | "organization-structure"
            | "salaries"
            | "payroll-summary"
            | "leave-requests" => true,
            "ai-settings"
            | "ai-usage"
            | "roxy-monitoring"
            | "storage-audit"
            | "deployment-monitoring"
            | "database-tools"
            | "api-controls"
            | "spreadsheet-settings" => false,
            _ => true,
        }
    }
}

// Resolve PHP aliases before applying the same policy to the resource and all of its actions.
pub(super) fn resource(path: &str) -> Option<&str> {
    let path = path.trim_end_matches('/');
    let path = match path {
        "/actions/export_rekap_farmasi.php"
        | "/actions/import_sales_excel.php"
        | "/actions/download_import_sales_template.php" => return Some("pharmacy-summary"),
        "/actions/koreksi_nama_konsumen.php" => return Some("consumers"),
        "/ajax/gaji_duty_hours.php" => return Some("salaries"),
        "/dashboard/pharmacy-summary/identity-ocr" => return None,
        "/dashboard/training-groups/presence" => return None,
        "/ajax/deployment_status.php" => return Some("deployment-monitoring"),
        "/ajax/ai_usage_queue_status.php" => return Some("ai-usage"),
        "/ajax/farmasi_audit_duty_hours.php" => return Some("pharmacy-billing-audit"),
        "/actions/roxy_correction_review_action.php" => return Some("roxy-corrections"),
        _ if path.ends_with(".php") => PAGES.iter().find(|(old, _)| *old == path).map_or(path, |(_, new)| *new),
        _ => path,
    };
    let relative = path.strip_prefix("/dashboard/")?;
    let mut parts = relative.split('/');
    let page = parts.next()?;
    let action = parts.next();
    Some(match page {
        "consumers" if action == Some("missing-profiles") => "missing-profiles",
        "police_partnership_recap.php" => "police-partnership-recap",
        "manage_users_action.php" | "manage_users_export.php" => "user-management",
        "validasi_action.php" => "user-validations",
        "tracking_cuti_resign_action.php" => "leave-monitoring",
        "resign-history" => "leave-history",
        "candidate-interviews" if matches!(parts.next(), Some("finish" | "decision" | "reset" | "remove-reviewer")) => {
            "recruitment-management"
        }
        "candidates" if action.is_some() => "recruitment-management",
        "candidates_export.php" | "candidate_decision.php" | "candidate-decisions" => "recruitment-management",
        "candidates"
        | "candidate-details"
        | "candidate-interviews"
        | "candidate-documents"
        | "candidate_detail.php"
        | "candidate_interview_multi.php" => "recruitment-candidates",
        "disciplinary_committee_action.php" | "disciplinary-reductions" => "disciplinary-cases",
        "disciplinary_medical_reduction_settings_action.php" => "reduction-settings",
        "general_affair_kerjasama_action.php" => "cooperation-settings",
        "general_affair_kerjasama_history_export.php" => "cooperation-history",
        "events" if relative.ends_with("/participants") || relative.ends_with("/groups") => return None,
        "event_action.php" | "event_delete.php" => "events",
        "restaurant_settings_action.php" => "restaurant-settings",
        "restaurant_consumption_action.php" | "restaurant_consumption_export.php" => "restaurant-consumptions",
        "reimbursement_action.php" | "reimbursement_delete.php" | "reimbursement_pay.php" => "reimbursements",
        "specialist_medics_export.php" => "specialist-medics",
        "specialist_medical_authority_action.php" => "specialist-authorizations",
        "specialist_operation_validation_action.php"
        | "specialist_operation_recap_export.php"
        | "specialist_operation_records.php" => "specialist-operations",
        "persyaratan_jabatan_action.php" => "promotion-requirements",
        "review_pengajuan_jabatan_action.php" => "promotion-reviews",
        "promotion-requests" if relative.ends_with("/decision") || relative.ends_with("/delete") => "promotion-reviews",
        "document_manage_action.php" => "document-management",
        "announcements"
            if action.is_some_and(|id| id.parse::<i32>().is_ok())
                && parts.next() == Some("dismiss")
                && parts.next().is_none() =>
        {
            return None;
        }
        "announcement_manage_action.php" => "announcements",
        "input_dokumen_medis_action.php" => "medical-documents",
        "police-partnership" if action == Some("recap") => "police-partnership-recap",
        "police_partnership_recap_export.php" | "police_partnership_pay_process.php" => "police-partnership-recap",
        "laporan_absensi_export.php" => "attendance-report",
        "ai_settings_action.php" => "ai-settings",
        "sync_from_sheet.php" => "spreadsheet-settings",
        "gaji_action.php" | "gaji_generate_manual.php" | "gaji_pay_process.php" => "salaries",
        "pengajuan_cuti_resign_action.php" => "leave-requests",
        "rekam_medis_view.php"
        | "rekam_medis_edit.php"
        | "rekam_medis_delete.php"
        | "rekam_medis.php"
        | "rekam_medis_action.php"
        | "rekam_medis_edit_action.php" => "medical-records",
        "operasi_plastik_action.php" => "plastic-surgeries",
        "rekap_delete_bulk.php" => "medical-services",
        "account-settings"
        | "heartbeat"
        | "live-chat"
        | "shared-music"
        | "roxy-chat"
        | "data"
        | "dispatcher"
        | "dispatcher-monitoring" => return None,
        _ => page,
    })
}
