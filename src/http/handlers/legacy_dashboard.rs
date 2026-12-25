use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Request;
use laravel::prelude::Redirect;

use super::medical_record_sources::selected_unit;
use crate::models::UserRh;

pub const PAGES: &[(&str, &str)] = &[
    ("/dashboard/emt_doj.php", "/dashboard/emt-doj"),
    ("/dashboard/identity_test.php", "/dashboard/identity-scanner"),
    (
        "/dashboard/medical_center_records_list.php",
        "/dashboard/medical-center-records",
    ),
    ("/dashboard/setting_spreadsheet.php", "/dashboard/spreadsheet-settings"),
    (
        "/dashboard/struktur_organisasi.php",
        "/dashboard/organization-structure",
    ),
    ("/dashboard/regulasi.php", "/dashboard/ems-regulations"),
    ("/dashboard/rekap_farmasi_v2.php", "/dashboard/pharmacy-summary"),
    ("/dashboard/rekap_gaji.php", "/dashboard/payroll-summary"),
    ("/dashboard/setting_akun.php", "/dashboard/account-settings"),
    ("/dashboard/index.php", "/dashboard"),
    ("/dashboard/medical_roster.php", "/dashboard/medical-directory"),
    ("/dashboard/police_partnership.php", "/dashboard/police-partnership"),
    ("/dashboard/dokumen.php", "/dashboard/documents"),
    ("/dashboard/ai_assistant.php", "/dashboard/roxy-chat"),
    ("/dashboard/ai_assistant_monitoring.php", "/dashboard/roxy-monitoring"),
    ("/dashboard/ai_usage_monitoring.php", "/dashboard/ai-usage"),
    ("/dashboard/ai_assistant_knowledge.php", "/dashboard/roxy-knowledge"),
    ("/dashboard/ems_services.php", "/dashboard/medical-services"),
    ("/dashboard/rekam_medis_list.php", "/dashboard/medical-records"),
    ("/dashboard/operasi_plastik.php", "/dashboard/plastic-surgeries"),
    (
        "/dashboard/sertifikat_heli_pendaftaran.php",
        "/dashboard/heli-certificate-registration",
    ),
    ("/dashboard/dispatcher.php", "/dashboard/dispatcher"),
    (
        "/dashboard/dispatcher_monitoring.php",
        "/dashboard/dispatcher-monitoring",
    ),
    ("/dashboard/input_dokumen_medis.php", "/dashboard/medical-documents"),
    (
        "/dashboard/medical_center_records_monitor.php",
        "/dashboard/medical-center-monitoring",
    ),
    ("/dashboard/rekap_farmasi.php", "/dashboard/pharmacy-summary"),
    ("/dashboard/konsumen.php", "/dashboard/consumers"),
    ("/dashboard/ranking.php", "/dashboard/medical-ranking"),
    ("/dashboard/absensi_ems.php", "/dashboard/web-work-hours"),
    ("/dashboard/laporan_absensi.php", "/dashboard/attendance-report"),
    (
        "/dashboard/farmasi_billing_audit.php",
        "/dashboard/pharmacy-billing-audit",
    ),
    ("/dashboard/reimbursement.php", "/dashboard/reimbursements"),
    (
        "/dashboard/restaurant_consumption.php",
        "/dashboard/restaurant-consumptions",
    ),
    (
        "/dashboard/general_affair_kerjasama.php",
        "/dashboard/cooperation-settings",
    ),
    (
        "/dashboard/general_affair_kerjasama_history.php",
        "/dashboard/cooperation-history",
    ),
    (
        "/dashboard/general_affair_kerjasama_input.php",
        "/dashboard/cooperation-inputs",
    ),
    ("/dashboard/gaji.php", "/dashboard/salaries"),
    ("/dashboard/regulasi_medis.php", "/dashboard/medical-regulations"),
    ("/dashboard/regulasi_farmasi.php", "/dashboard/pharmacy-packages"),
    (
        "/dashboard/regulasi_roxwood_hospital.php",
        "/dashboard/hospital-regulations",
    ),
    ("/dashboard/pengajuan_jabatan.php", "/dashboard/promotion-requests"),
    ("/dashboard/pengajuan_cuti_resign.php", "/dashboard/leave-requests"),
    (
        "/dashboard/disciplinary_points_monitor.php",
        "/dashboard/disciplinary-monitor",
    ),
    ("/dashboard/training_group_generator.php", "/dashboard/training-groups"),
    ("/dashboard/user_availability.php", "/dashboard/user-availability"),
    ("/dashboard/document_manage.php", "/dashboard/document-management"),
    ("/dashboard/announcement_manage.php", "/dashboard/announcements"),
    ("/dashboard/surat_monitoring.php", "/dashboard/letter-monitoring"),
    ("/dashboard/ai_settings.php", "/dashboard/ai-settings"),
    ("/dashboard/ai_settings_personal.php", "/dashboard/roxy-chat"),
    ("/dashboard/api_controls.php", "/dashboard/api-controls"),
    ("/dashboard/storage_audit.php", "/dashboard/storage-audit"),
    ("/dashboard/ocr_api_status.php", "/dashboard/ocr-api-status"),
    ("/dashboard/manage_users.php", "/dashboard/user-management"),
    ("/dashboard/tracking_cuti_resign.php", "/dashboard/leave-monitoring"),
    ("/dashboard/history_cuti_resign.php", "/dashboard/leave-history"),
    ("/dashboard/validasi.php", "/dashboard/user-validations"),
    ("/dashboard/candidates.php", "/dashboard/candidates"),
    (
        "/dashboard/assistant_manager_candidates.php",
        "/dashboard/assistant-manager-candidates",
    ),
    (
        "/dashboard/disciplinary_indications.php",
        "/dashboard/disciplinary-indications",
    ),
    (
        "/dashboard/disciplinary_warning_letters.php",
        "/dashboard/warning-letters",
    ),
    ("/dashboard/disciplinary_cases.php", "/dashboard/disciplinary-cases"),
    (
        "/dashboard/disciplinary_point_reduction_requests.php",
        "/dashboard/reduction-requests",
    ),
    (
        "/dashboard/disciplinary_point_reduction_validation.php",
        "/dashboard/reduction-reviews",
    ),
    (
        "/dashboard/disciplinary_medical_reduction_settings.php",
        "/dashboard/reduction-settings",
    ),
    ("/dashboard/sertifikat_heli.php", "/dashboard/heli-certificates"),
    ("/dashboard/events.php", "/dashboard/event-registration"),
    ("/dashboard/event_manage.php", "/dashboard/events"),
    ("/dashboard/restaurant_settings.php", "/dashboard/restaurant-settings"),
    ("/dashboard/blacklist_names.php", "/dashboard/consumer-blacklist"),
    ("/dashboard/specialist_medics.php", "/dashboard/specialist-medics"),
    (
        "/dashboard/specialist_operation_recap.php",
        "/dashboard/specialist-operations",
    ),
    (
        "/dashboard/specialist_training_recap.php",
        "/dashboard/specialist-training",
    ),
    (
        "/dashboard/specialist_promotion_assessment.php",
        "/dashboard/specialist-assessments",
    ),
    (
        "/dashboard/persyaratan_jabatan.php",
        "/dashboard/promotion-requirements",
    ),
    (
        "/dashboard/review_pengajuan_jabatan.php",
        "/dashboard/promotion-reviews",
    ),
    (
        "/dashboard/specialist_authorizations.php",
        "/dashboard/specialist-authorizations",
    ),
    ("/dashboard/forensic_medics.php", "/dashboard/forensic-medics"),
    (
        "/dashboard/forensic_medical_records_list.php",
        "/dashboard/forensic/medical",
    ),
    (
        "/dashboard/forensic_private_patients.php",
        "/dashboard/forensic/patients",
    ),
    ("/dashboard/forensic_visum_results.php", "/dashboard/forensic/visum"),
    ("/dashboard/forensic_archive.php", "/dashboard/forensic/archive"),
    (
        "/dashboard/forensic_private_access_manage.php",
        "/dashboard/forensic-access",
    ),
    ("/dashboard/surat_menyurat.php", "/dashboard/letter-registry"),
    ("/dashboard/secretary_file_registry.php", "/dashboard/secretary/files"),
    ("/dashboard/secretary_visit_agenda.php", "/dashboard/secretary/visits"),
    (
        "/dashboard/secretary_internal_coordination.php",
        "/dashboard/secretary/coordination",
    ),
    (
        "/dashboard/secretary_confidential_letters.php",
        "/dashboard/secretary/confidential",
    ),
    (
        "/dashboard/deployment_monitoring.php",
        "/dashboard/deployment-monitoring",
    ),
    ("/dashboard/database_tools.php", "/dashboard/database-tools"),
];

pub async fn index(Authenticated(user): Authenticated<UserRh>, request: Request) -> laravel::Result<Redirect> {
    let Some((_, destination)) = PAGES.iter().find(|(path, _)| *path == request.path()) else {
        laravel::abort!(404);
    };
    if request.path() == "/dashboard/ai_settings_personal.php" {
        return Ok(super::ai_settings::personal_legacy(Authenticated(user)).await);
    }
    if request.path() == "/dashboard/ai_assistant_knowledge.php" && !super::roxy_knowledge::can_manage(&user) {
        return Ok(Redirect::to("/dashboard/roxy-chat").with(
            "status",
            "Hanya manager ke atas yang dapat mengelola basis pengetahuan Roxy.",
        ));
    }
    if request.path() == "/dashboard/ai_assistant_monitoring.php" && !user.is_programmer_roxwood() {
        return Ok(Redirect::to("/dashboard/roxy-chat")
            .with("status", "Monitoring Roxy hanya dapat diakses oleh Programmer Roxwood."));
    }
    if request.path() == "/dashboard/farmasi_billing_audit.php" {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        if params.get("ajax").is_some_and(|value| value == "review_detail") {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            for key in ["unit", "range", "from", "to", "focus_date", "focus_medic"] {
                if let Some(value) = params.get(key) {
                    query.append_pair(key, value);
                }
            }
            return Ok(Redirect::to(&format!(
                "/dashboard/pharmacy-billing-audit/review-detail?{}",
                query.finish()
            )));
        }
    }
    if request.path() == "/dashboard/database_tools.php" {
        super::operations::admin(&user).await?;
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        if let Some(name) = params.get("download") {
            let Some(path) = super::database_tools::legacy_download_path(name) else {
                laravel::abort!(404);
            };
            return Ok(Redirect::to(&path));
        }
        if params.get("export").is_some_and(|value| value == "1") {
            return Ok(Redirect::to("/dashboard/database-tools/export-sql"));
        }
    }
    if request.path() == "/dashboard/manage_users.php" {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(view) = params
            .get("view")
            .filter(|view| matches!(view.as_str(), "all" | "per_batch"))
        {
            query.append_pair("view", view);
        }
        if let Some(unit) = params
            .get("unit")
            .filter(|unit| matches!(unit.as_str(), "roxwood" | "alta"))
        {
            query.append_pair("unit", unit);
        }
        let check = params.contains_key("check_identity_duty");
        if check {
            query.append_pair("check_identity_duty", "1");
        }
        let query = query.finish();
        return Ok(Redirect::to(&format!(
            "{destination}{}{}",
            if query.is_empty() {
                String::new()
            } else {
                format!("?{query}")
            },
            if check { "#identity-audit" } else { "" }
        )));
    }
    if request.path() == "/dashboard/review_pengajuan_jabatan.php" {
        if user.role.trim().is_empty() || user.role.trim().eq_ignore_ascii_case("staff") {
            laravel::abort!(403);
        }
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        if let Some(id) = params
            .get("id")
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|id| *id > 0)
        {
            return Ok(Redirect::to(&format!("/dashboard/promotion-requests/{id}")));
        }
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (key, allowed) in [
            ("status", &["pending", "approved", "rejected"][..]),
            (
                "position",
                &["trainee", "paramedic", "co_asst", "general_practitioner", "specialist"][..],
            ),
        ] {
            if let Some(value) = params.get(key).map(|value| value.trim().to_ascii_lowercase()) {
                if allowed.contains(&value.as_str()) {
                    query.append_pair(key, &value);
                }
            }
        }
        let query = query.finish();
        return Ok(Redirect::to(&if query.is_empty() {
            destination.to_string()
        } else {
            format!("{destination}?{query}")
        }));
    }
    if request.path() == "/dashboard/sertifikat_heli_pendaftaran.php" {
        let period = request.uri().query().filter(|raw| raw.len() <= 2048).and_then(|raw| {
            url::form_urlencoded::parse(raw.as_bytes())
                .find(|(key, _)| key == "period")
                .and_then(|(_, value)| value.parse::<i32>().ok())
                .filter(|id| *id > 0)
        });
        return Ok(Redirect::to(match period {
            Some(id) => format!("{destination}?period={id}"),
            None => destination.to_string(),
        }));
    }
    if request.path() == "/dashboard/input_dokumen_medis.php" {
        let medic = request.uri().query().filter(|raw| raw.len() <= 2048).and_then(|raw| {
            url::form_urlencoded::parse(raw.as_bytes())
                .find(|(key, _)| key == "medic_id")
                .and_then(|(_, value)| value.parse::<i32>().ok())
                .filter(|id| *id > 0)
        });
        return Ok(Redirect::to(match medic {
            Some(id) => format!("{destination}?medic_id={id}"),
            None => destination.to_string(),
        }));
    }
    if request.path() == "/dashboard/ai_assistant_knowledge.php" {
        let edit = request.uri().query().filter(|raw| raw.len() <= 2048).and_then(|raw| {
            url::form_urlencoded::parse(raw.as_bytes())
                .find(|(key, _)| key == "edit")
                .and_then(|(_, value)| value.parse::<i32>().ok())
                .filter(|id| *id > 0)
        });
        return Ok(Redirect::to(match edit {
            Some(id) => format!("{destination}?edit={id}"),
            None => destination.to_string(),
        }));
    }
    if request.path() == "/dashboard/struktur_organisasi.php" {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        if params.get("view").is_some_and(|view| view == "pdf") {
            let orientation = if params
                .get("orientation")
                .is_some_and(|value| value.eq_ignore_ascii_case("P"))
            {
                "portrait"
            } else {
                "landscape"
            };
            return Ok(Redirect::to(format!(
                "/dashboard/organization-structure/pdf?orientation={orientation}&preview=1"
            )));
        }
        return Ok(Redirect::to(*destination));
    }
    if matches!(
        request.path(),
        "/dashboard/tracking_cuti_resign.php" | "/dashboard/pengajuan_cuti_resign.php"
    ) {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if request.path() == "/dashboard/tracking_cuti_resign.php" {
            if let Some(status) = params
                .get("status")
                .filter(|value| matches!(value.as_str(), "all" | "active" | "on_cuti" | "resigned"))
            {
                query.append_pair("status", status);
            }
            if let Some(batch) = params
                .get("batch")
                .and_then(|value| value.parse::<i32>().ok())
                .filter(|n| *n >= 0)
            {
                query.append_pair("batch", &batch.to_string());
            }
        } else if let Some(tab) = params
            .get("tab")
            .filter(|value| matches!(value.as_str(), "cuti" | "resign" | "approval"))
        {
            query.append_pair("tab", tab);
        }
        let query = query.finish();
        return Ok(Redirect::to(if query.is_empty() {
            destination.to_string()
        } else {
            format!("{destination}?{query}")
        }));
    }
    if matches!(
        request.path(),
        "/dashboard/general_affair_kerjasama_history.php" | "/dashboard/general_affair_kerjasama_input.php"
    ) {
        let key = if request.path() == "/dashboard/general_affair_kerjasama_history.php" {
            "institution_id"
        } else {
            "cooperation_id"
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(raw) = request.uri().query().filter(|raw| raw.len() <= 2048) {
            for (name, value) in url::form_urlencoded::parse(raw.as_bytes()) {
                if matches!(name.as_ref(), "range" | "from" | "to")
                    || (name == key && value.parse::<i64>().is_ok_and(|id| id > 0))
                {
                    query.append_pair(&name, &value);
                }
            }
        }
        let query = query.finish();
        return Ok(Redirect::to(if query.is_empty() {
            destination.to_string()
        } else {
            format!("{destination}?{query}")
        }));
    }
    if request.path() == "/dashboard/training_group_generator.php" {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let batch = params
            .get("batch")
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|batch| (1..=26).contains(batch));
        let format = params
            .get("export")
            .map(String::as_str)
            .filter(|format| matches!(*format, "text" | "excel"))
            .filter(|_| batch.is_some());
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(batch) = batch {
            query.append_pair("batch", &batch.to_string());
        }
        if let Some(format) = format {
            query.append_pair("format", format);
        }
        if let Some(unit) = params
            .get("unit")
            .filter(|unit| matches!(unit.as_str(), "roxwood" | "alta"))
        {
            query.append_pair("unit", unit);
        }
        let target = if format.is_some() {
            "/dashboard/training-groups/export"
        } else {
            destination
        };
        let query = query.finish();
        return Ok(Redirect::to(if query.is_empty() {
            target.to_string()
        } else {
            format!("{target}?{query}")
        }));
    }
    if request.path() == "/dashboard/laporan_absensi.php" {
        if request.uri().query().is_none() {
            return Ok(Redirect::to(*destination));
        }
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let range = match params.get("type").map(String::as_str).unwrap_or("monthly") {
            "daily" => "daily",
            "weekly" => "weekly",
            "monthly" => "monthly",
            "custom" => "custom",
            _ => "daily",
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("range", range);
        for key in match range {
            "daily" => &["start"][..],
            "custom" => &["start", "end"][..],
            _ => &[][..],
        } {
            if let Some(value) = params.get(*key) {
                query.append_pair(key, value);
            }
        }
        return Ok(Redirect::to(&format!("{destination}?{}", query.finish())));
    }
    if request.path() == "/dashboard/rekam_medis_list.php"
        || request.path() == "/dashboard/forensic_medical_records_list.php"
    {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let private = request.path() == "/dashboard/forensic_medical_records_list.php"
            || params.get("mode").is_some_and(|mode| mode == "forensic_private");
        let destination = if private {
            "/dashboard/forensic/medical"
        } else {
            destination
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (source, target) in [
            ("search", "search"),
            ("date_from", "from"),
            ("date_to", "to"),
            ("unit", "unit"),
            ("page", "page"),
        ] {
            if let Some(value) = params.get(source) {
                query.append_pair(target, value);
            }
        }
        let query = query.finish();
        return Ok(Redirect::to(&if query.is_empty() {
            destination.to_string()
        } else {
            format!("{destination}?{query}")
        }));
    }
    if matches!(
        request.path(),
        "/dashboard/specialist_medics.php" | "/dashboard/forensic_medics.php"
    ) {
        let params: std::collections::HashMap<_, _> = request
            .uri()
            .query()
            .filter(|raw| raw.len() <= 2048)
            .map(|raw| url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(position) = params.get("position") {
            let position = super::promotion_requests::normalize_position(position);
            if matches!(
                position.as_str(),
                "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
            ) {
                query.append_pair("position", &position);
            }
        }
        if let Some(unit) = params
            .get("unit")
            .filter(|unit| matches!(unit.as_str(), "roxwood" | "alta"))
        {
            query.append_pair("unit", unit);
        }
        if request.path() == "/dashboard/specialist_medics.php" {
            if let Some(view) = params
                .get("view")
                .filter(|view| matches!(view.as_str(), "local" | "source"))
            {
                query.append_pair("view", view);
            }
            if let Some(search) = params.get("search").filter(|search| search.chars().count() <= 100) {
                query.append_pair("search", search);
            }
        }
        let query = query.finish();
        return Ok(Redirect::to(if query.is_empty() {
            destination.to_string()
        } else {
            format!("{destination}?{query}")
        }));
    }
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    if matches!(
        request.path(),
        "/dashboard/rekap_farmasi.php" | "/dashboard/rekap_farmasi_v2.php" | "/dashboard/farmasi_billing_audit.php"
    ) {
        if let Some(raw) = request.uri().query().filter(|raw| raw.len() <= 2048) {
            for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
                let target = match key.as_ref() {
                    "unit" | "range" | "from" | "to" | "search" | "view" => key.as_ref(),
                    "show_all" if request.path() != "/dashboard/farmasi_billing_audit.php" => "show_all",
                    "focus_date" if request.path() == "/dashboard/farmasi_billing_audit.php" => "focus_date",
                    "focus_medic" if request.path() == "/dashboard/farmasi_billing_audit.php" => "focus_medic",
                    _ => continue,
                };
                query.append_pair(target, &value);
            }
            let query = query.finish();
            return Ok(Redirect::to(&if query.is_empty() {
                destination.to_string()
            } else {
                format!("{destination}?{query}")
            }));
        }
    }
    if request.path() == "/dashboard/events.php" {
        if let Some((_, value)) = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .find(|(name, _)| name == "id")
        {
            if let Ok(id) = value.parse::<i32>() {
                if id > 0 {
                    return Ok(Redirect::to(&format!("{destination}?id={id}")));
                }
            }
        }
    }
    if request.path() == "/dashboard/document_manage.php" {
        if let Some((_, value)) = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .find(|(name, _)| name == "edit")
        {
            if let Ok(id) = value.parse::<i32>() {
                if id > 0 {
                    return Ok(Redirect::to(&format!("{destination}?edit={id}")));
                }
            }
        }
    }
    if matches!(
        request.path(),
        "/dashboard/dokumen.php" | "/dashboard/document_manage.php"
    ) {
        let key = if request.path() == "/dashboard/dokumen.php" {
            "folder"
        } else {
            "browse_folder"
        };
        if let Some((_, value)) = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .find(|(name, _)| name == key)
        {
            if let Ok(id) = value.parse::<i32>() {
                if id > 0 {
                    return Ok(Redirect::to(&format!("{destination}?{key}={id}")));
                }
            }
        }
    }
    if request.path() == "/dashboard/konsumen.php" {
        if let Some(raw) = request.uri().query().filter(|query| query.len() <= 2048) {
            let params: std::collections::HashMap<_, _> =
                url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect();
            if params.contains_key("q")
                || params.get("search").is_some_and(|value| value == "1")
                || params.contains_key("start_date")
                || params.contains_key("end_date")
            {
                for (source, target) in [
                    ("q", "search"),
                    ("start_date", "from"),
                    ("end_date", "to"),
                    ("range", "range"),
                    ("unit", "unit"),
                    ("page", "page"),
                ] {
                    if let Some(value) = params.get(source) {
                        query.append_pair(target, value);
                    }
                }
                if params.get("search").is_some_and(|value| value == "1") {
                    query.append_pair("submitted", "1");
                }
                let query = query.finish();
                let destination = if query.is_empty() {
                    destination.to_string()
                } else {
                    format!("{destination}?{query}")
                };
                return Ok(Redirect::to(&destination));
            }
        }
    }
    if let Some(raw) = request.uri().query().filter(|query| query.len() <= 2048) {
        for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
            if request.path() == "/dashboard/pengajuan_jabatan.php"
                && key == "debug"
                && !value.is_empty()
                && value != "0"
            {
                query.append_pair("debug", "1");
            }
            if matches!(
                request.path(),
                "/dashboard/candidates.php" | "/dashboard/assistant_manager_candidates.php"
            ) {
                match key.as_ref() {
                    "batch" | "status" | "per_page" => {
                        query.append_pair(&key, &value);
                    }
                    "recruitment_settings_saved" | "delete_error" | "override_success" if value == "1" => {
                        query.append_pair(&key, "1");
                    }
                    "interview_refresh" if matches!(value.as_ref(), "deleted" | "reset" | "recalculated") => {
                        query.append_pair(&key, &value);
                    }
                    "interview_refresh_error" => {
                        query.append_pair(&key, "1");
                    }
                    "override_error" => {
                        let reason = match value.as_ref() {
                            "reason" | "target" | "position" | "batch" | "missing" | "state" => value.as_ref(),
                            _ => "unknown",
                        };
                        query.append_pair(&key, reason);
                    }
                    _ => {}
                }
            }
            if matches!(
                key.as_ref(),
                "unit" | "search" | "range" | "from" | "to" | "page" | "week" | "start" | "end" | "position" | "view"
            ) {
                query.append_pair(&key, &value);
            }
        }
    }
    let query = query.finish();
    let destination = if query.is_empty() {
        destination.to_string()
    } else {
        format!("{destination}?{query}")
    };
    Ok(Redirect::to(&destination))
}

pub async fn medical_record(Authenticated(user): Authenticated<UserRh>, request: Request) -> laravel::Result<Redirect> {
    medical_record_destination(&user, &request, false, false).await
}

pub async fn medical_record_edit(
    Authenticated(user): Authenticated<UserRh>,
    request: Request,
) -> laravel::Result<Redirect> {
    medical_record_destination(&user, &request, true, false).await
}

async fn medical_record_destination(
    user: &UserRh,
    request: &Request,
    edit: bool,
    force_private: bool,
) -> laravel::Result<Redirect> {
    let raw = request.uri().query().unwrap_or_default();
    let mut id = None;
    let mut unit = None;
    let mut private = force_private;
    for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
        match key.as_ref() {
            "id" => id = value.parse::<i32>().ok().filter(|id| *id > 0),
            "unit" if matches!(value.as_ref(), "roxwood" | "alta") => unit = Some(value.into_owned()),
            "mode" if !force_private => private = value == "forensic_private",
            _ => {}
        }
    }
    let Some(id) = id else {
        laravel::abort!(404);
    };
    if private {
        let row = db::query!(
            "SELECT r.id FROM ems2_private_record_links l JOIN medical_records r ON r.id=l.local_record_id
             WHERE l.source_id={id} AND r.visibility_scope='forensic_private'"
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            laravel::abort!(404);
        };
        let local_id: i32 = row.try_get("id")?;
        super::medical_records::ensure_private_record_access(user, local_id).await?;
        let destination = if edit {
            format!("/dashboard/forensic/medical-records/{local_id}/edit")
        } else {
            format!("/dashboard/forensic/medical/{local_id}")
        };
        return Ok(Redirect::to(&destination));
    }
    let (selected, _) = selected_unit(user, unit.clone()).await?;
    let local = db::query!(
        r#"SELECT r.id FROM medical_record_source_snapshots s
        JOIN medical_records r ON r.record_code=s.record_code
          AND r.patient_name=s.data->'cells'->>2 AND coalesce(nullif(nullif(nullif(btrim(r.patient_citizen_id), '-'), '—'), ''), '')=coalesce(nullif(nullif(nullif(btrim(s.data->'cells'->>4), '-'), '—'), ''), '')
        LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        WHERE s.source_id={id} AND NOT s.identity_conflict AND lower(s.unit_code)=lower({selected})
          AND coalesce(r.visibility_scope,'standard')='standard'
          AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({selected})
        LIMIT 1"#
    )
    .select_one()
    .await?;
    if let Some(local) = local {
        let local_id: i32 = local.try_get("id")?;
        let suffix = if edit { "/edit" } else { "" };
        return Ok(Redirect::to(&format!("/dashboard/medical-records/{local_id}{suffix}")));
    }
    let mut destination = format!("/dashboard/medical-records/source/{id}");
    if let Some(unit) = unit {
        destination.push_str(&format!("?unit={unit}"));
    }
    Ok(Redirect::to(&destination))
}

pub async fn medical_record_create(Authenticated(_): Authenticated<UserRh>) -> Redirect {
    Redirect::to("/dashboard/medical-records/create")
}

pub async fn resource_detail(
    Authenticated(user): Authenticated<UserRh>,
    request: Request,
) -> laravel::Result<Redirect> {
    let (key, prefix, suffix) = match request.path() {
        "/dashboard/candidate_detail.php" => ("id", "/dashboard/candidate-details/", ""),
        "/dashboard/candidate_interview_multi.php" => ("id", "/dashboard/candidate-interviews/", ""),
        "/dashboard/document_view.php" => ("id", "/dashboard/documents/", ""),
        "/dashboard/event_participants.php" => ("event_id", "/dashboard/events/", "/participants"),
        "/dashboard/forensic_medical_records_view.php" => {
            return medical_record_destination(&user, &request, false, true).await;
        }
        _ => {
            laravel::abort!(404);
        }
    };
    let id = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| value.parse::<i32>().ok())
        .filter(|id| *id > 0);
    let Some(id) = id else {
        laravel::abort!(404);
    };
    let mut target = format!("{prefix}{id}{suffix}");
    if request.path() == "/dashboard/candidate_detail.php" {
        let mut flags = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes()) {
            if matches!(key.as_ref(), "audit_regenerated" | "summary_regenerated") && value == "1" {
                flags.append_pair(&key, "1");
            }
        }
        let flags = flags.finish();
        if !flags.is_empty() {
            target.push('?');
            target.push_str(&flags);
        }
    }
    if request.path() == "/dashboard/document_view.php" {
        if let Some((_, query)) = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .find(|(name, value)| name == "q" && value.len() <= 200)
        {
            let mut encoded = url::form_urlencoded::Serializer::new(String::new());
            encoded.append_pair("q", &query);
            target.push('?');
            target.push_str(&encoded.finish());
        }
    }
    Ok(Redirect::to(&target))
}
