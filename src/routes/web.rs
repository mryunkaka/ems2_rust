use crate::http::handlers::attachment_previews;
use crate::http::handlers::database_tools;
use crate::http::handlers::forensic_access;
use crate::http::handlers::forensic_medics;
use crate::http::handlers::forensic_records;
use crate::http::handlers::identity_duty_audits;
use crate::http::handlers::legacy_dashboard;
use crate::http::handlers::letter_attachment_restorations;
use crate::http::handlers::letter_code_previews;
use crate::http::handlers::letter_registry;
use crate::http::handlers::live_chat;
use crate::http::handlers::medical_center_records;
use crate::http::handlers::operations;
use crate::http::handlers::organization_structure;
use crate::http::handlers::public_letter_requests;
use crate::http::handlers::public_recruitment;
use crate::http::handlers::recruitment_chat;
use crate::http::handlers::roxy_chat;
use crate::http::handlers::roxy_corrections;
use crate::http::handlers::roxy_knowledge;
use crate::http::handlers::secretary_records;
use crate::http::handlers::secure_files;
use crate::http::handlers::shared_music;
use crate::http::handlers::spreadsheet_settings;
use crate::http::handlers::web_push;
use crate::http::handlers::{account_settings, ai_monitoring, ai_queue, ai_settings, candidate_interviews};
use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{
    activity_feed, announcements, api_controls, attendance, auth, celebrations, consumer_blacklist,
    consumer_transactions, consumers, cooperation_history, cooperation_inputs, cooperation_settings, dashboard,
    disciplinary_cases, disciplinary_indications, disciplinary_monitor, dispatcher, dispatcher_monitoring,
    document_library, document_management, emt_doj, event_registrations, events, heli_certificates,
    helicopter_certificate_registrations, hospital_regulations, identity_ocr, identity_records, leave_monitoring,
    leave_requests, manual_reductions, medical_center_monitor, medical_directory, medical_documents,
    medical_record_sources, medical_records, medical_regulations, medical_services, notifications, ocr_api_status,
    pharmacy_audits, pharmacy_packages, pharmacy_summary, plastic_surgeries, police_partnerships, promotion_requests,
    promotion_requirements, rankings, recruitment_candidates, reduction_requests, reduction_reviews,
    reduction_settings, reimbursements, restaurant_consumptions, restaurant_settings, salaries, specialist_authorities,
    specialist_medics, specialist_operations, specialist_training, training_groups, user_availability, user_management,
    user_validations, warning_letters, welcome,
};

pub fn routes(route: &mut Router) {
    for (path, _) in legacy_dashboard::PAGES {
        route.get(path, legacy_dashboard::index);
    }
    route.get("/dashboard/rekam_medis_view.php", legacy_dashboard::medical_record);
    route.get("/dashboard/rekam_medis_edit.php", legacy_dashboard::medical_record_edit);
    route.get("/dashboard/rekam_medis_delete.php", legacy_dashboard::medical_record);
    route.get("/dashboard/rekam_medis.php", legacy_dashboard::medical_record_create);
    for path in [
        "/dashboard/candidate_detail.php",
        "/dashboard/candidate_interview_multi.php",
        "/dashboard/document_view.php",
        "/dashboard/event_participants.php",
        "/dashboard/forensic_medical_records_view.php",
    ] {
        route.get(path, legacy_dashboard::resource_detail);
    }
    route.get(
        "/dashboard/forensic_medical_records.php",
        medical_records::legacy_private_create,
    );
    route.get("/ajax/deployment_status.php", operations::deployment_status);
    route.get("/", welcome::show);
    route.redirect("/index.php", "/dashboard/rekap_farmasi.php");
    route.get("/public", public_recruitment::legacy_medical);
    route.get("/public/index.php", public_recruitment::legacy_medical);
    route.get("/public/ga_recruitment.php", public_recruitment::legacy_assistant);
    route
        .post("/public/index.php", public_recruitment::legacy_medical_enter)
        .middleware(public_recruitment::require_open_portal)
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route
        .post("/public/ga_recruitment.php", public_recruitment::legacy_assistant_enter)
        .middleware(public_recruitment::require_open_portal)
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route.get("/public/recruitment_closed.php", public_recruitment::legacy_closed);
    route.get("/public/pindah.php", welcome::relocation_notice);
    route.get("/pindah.php", welcome::relocation_notice);
    route.get("/public/ai_test.php", public_recruitment::legacy_assessment);
    route
        .post("/public/recruitment_submit.php", public_recruitment::legacy_store)
        .middleware(laravel::http::middleware::Throttle::per_minute(5));
    route
        .post("/public/ai_test_submit.php", public_recruitment::legacy_submit_test)
        .middleware(laravel::http::middleware::Throttle::per_minute(5));
    route.get("/public/recruitment_done.php", public_recruitment::legacy_done);
    route.get("/public/recruitment_form.php", public_recruitment::legacy_medical_form);
    route.get(
        "/public/recruitment_form_assistant_manager.php",
        public_recruitment::legacy_assistant_form,
    );
    route.get("/ajax/search_recruitment_user.php", public_recruitment::staff_search);
    route.get("/public/recruitment/{track}", public_recruitment::index);
    route
        .post("/public/recruitment/{track}", public_recruitment::enter)
        .middleware(public_recruitment::require_open_portal)
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route
        .get("/public/recruitment/{track}/form", public_recruitment::form)
        .middleware(public_recruitment::require_open_portal);
    route
        .post("/public/recruitment/{track}/form", public_recruitment::store)
        .middleware(public_recruitment::require_open_portal)
        .middleware(laravel::http::middleware::Throttle::per_minute(5));
    route
        .get("/public/recruitment/{track}/assessment", public_recruitment::test)
        .middleware(public_recruitment::require_open_portal);
    route
        .post(
            "/public/recruitment/{track}/assessment/start",
            public_recruitment::start_test,
        )
        .middleware(public_recruitment::require_open_portal)
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route
        .post(
            "/public/recruitment/{track}/assessment",
            public_recruitment::submit_test,
        )
        .middleware(public_recruitment::require_open_portal)
        .middleware(laravel::http::middleware::Throttle::per_minute(5));
    route
        .get("/public/recruitment/{track}/done", public_recruitment::done)
        .middleware(public_recruitment::require_open_portal);
    route.post("/public/recruitment/{track}/reset", public_recruitment::reset);
    route.get("/public/recruitment/{track}/chat", recruitment_chat::public_index);
    route.get("/public/recruitment/{track}/live-chat", live_chat::public_index);
    route
        .post(
            "/public/recruitment/{track}/live-chat/presence",
            live_chat::public_presence,
        )
        .middleware(laravel::http::middleware::Throttle::per_minute(20));
    route
        .post("/public/recruitment/{track}/live-chat", live_chat::public_store)
        .middleware(laravel::http::middleware::Throttle::per_minute(20));
    route
        .post(
            "/public/recruitment/{track}/live-chat/{id}/update",
            live_chat::public_update,
        )
        .middleware(laravel::http::middleware::Throttle::per_minute(30));
    route
        .post(
            "/public/recruitment/{track}/chat/messages/{id}/update",
            recruitment_chat::public_update,
        )
        .middleware(laravel::http::middleware::Throttle::per_minute(30));
    route
        .post("/public/recruitment/{track}/chat", recruitment_chat::public_store)
        .middleware(laravel::http::middleware::Throttle::per_minute(20));
    route.get("/public/letter-request", public_letter_requests::index);
    route.get("/public/surat_instansi.php", public_letter_requests::index);
    route
        .get("/public/letter-request/code", public_letter_requests::preview)
        .middleware(laravel::http::middleware::Throttle::per_minute(30));
    route
        .post("/public/letter-request", public_letter_requests::store)
        .middleware(laravel::http::middleware::Throttle::per_minute(5));
    route
        .post("/actions/submit_surat_instansi.php", public_letter_requests::store)
        .middleware(laravel::http::middleware::Throttle::per_minute(5));
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::login);
        route.get("/auth/login.php", auth::legacy_login);
        route
            .post("/login", auth::authenticate)
            .middleware(laravel::http::middleware::Throttle::per_minute(5));
        route
            .post("/auth/login_process.php", auth::legacy_login_process)
            .middleware(laravel::http::middleware::Throttle::per_minute(5));
        route
            .post("/register", auth::register)
            .middleware(laravel::http::middleware::Throttle::per_minute(5));
        route
            .post("/auth/register_process.php", auth::register)
            .middleware(laravel::http::middleware::Throttle::per_minute(5));
    });
    route.post("/logout", auth::logout);
    route
        .get("/auth/logout.php", auth::logout_confirmation)
        .middleware(Authenticate);
    route.post("/auth/logout.php", auth::logout);
    route.get("/auth/check_session.php", auth::session_status);
    route.get("/dashboard/account-settings", account_settings::index);
    route.get("/dashboard/account-settings/photo", account_settings::photo);
    route.post("/dashboard/account-settings/photo", account_settings::upload_photo);
    route.post("/dashboard/account-settings", account_settings::update);
    route.post("/dashboard/setting_akun_action.php", account_settings::legacy_update);
    route.post(
        "/dashboard/setting_akun_quick_save.php",
        account_settings::legacy_quick_save,
    );
    route.post(
        "/dashboard/setting_akun_delete_document.php",
        account_settings::legacy_delete_document,
    );
    route.post(
        "/dashboard/account-settings/academy-documents",
        account_settings::academy_store,
    );
    route.post(
        "/dashboard/account-settings/academy-documents/{id}",
        account_settings::academy_update,
    );
    route.post(
        "/dashboard/account-settings/academy-documents/{id}/delete",
        account_settings::academy_destroy,
    );
    route.get(
        "/dashboard/account-settings/academy-documents/{id}",
        account_settings::academy_download,
    );
    route.get(
        "/dashboard/account-settings/documents/{name}",
        account_settings::download,
    );
    route
        .get(
            "/ajax/get_cooperation_member_status.php",
            pharmacy_summary::cooperation_member,
        )
        .middleware(laravel::http::middleware::Throttle::per_minute(60));
    route.get("/ajax/search_user_rh.php", crate::http::handlers::staff_search::users);
    route.get("/ajax/search_dpjp.php", crate::http::handlers::staff_search::doctors);
    route.get(
        "/ajax/search_available_managers.php",
        crate::http::handlers::staff_search::available,
    );
    route.get("/dashboard", dashboard::show).middleware(Authenticate);
    route.get("/dashboard/data", dashboard::legacy_data);
    route.get("/dashboard/dashboard_data.php", dashboard::legacy_data);
    route.get("/dashboard/dashboard_data_medis.php", dashboard::legacy_medical_data);
    route.post("/dashboard/heartbeat", pharmacy_summary::global_heartbeat);
    route.get("/dashboard/shared-music", shared_music::index);
    route.post("/dashboard/shared-music/queue", shared_music::store);
    route.post("/dashboard/shared-music/{id}/play", shared_music::play);
    route.post("/dashboard/shared-music/{id}/skip", shared_music::skip);
    route.post("/dashboard/shared-music/{id}/ended", shared_music::ended);
    route.post("/dashboard/shared-music/{id}/delete", shared_music::destroy);
    route.get("/dashboard/recruitment-chat", recruitment_chat::inbox);
    route.get("/dashboard/recruitment-chat/{id}", recruitment_chat::show);
    route.post(
        "/dashboard/recruitment-chat/messages/{id}/update",
        recruitment_chat::update,
    );
    route
        .post("/dashboard/recruitment-chat/{id}", recruitment_chat::store)
        .middleware(laravel::http::middleware::Throttle::per_minute(30));
    route.get("/dashboard/live-chat", live_chat::index);
    route.post("/dashboard/live-chat/presence", live_chat::presence);
    route.post("/dashboard/live-chat/messages", live_chat::store);
    route.post("/dashboard/live-chat/messages/{id}/update", live_chat::update);
    route.post("/dashboard/live-chat/messages/{id}/delete", live_chat::destroy);
    route.get(
        "/dashboard/heli-certificate-registration",
        helicopter_certificate_registrations::index,
    );
    route.post(
        "/dashboard/heli-certificate-registration",
        helicopter_certificate_registrations::store,
    );
    route.post(
        "/dashboard/heli-certificate-registration/{registration_id}/cancel",
        helicopter_certificate_registrations::cancel,
    );
    route.post(
        "/dashboard/sertifikat_heli_action.php",
        helicopter_certificate_registrations::legacy,
    );
    route.get("/dashboard/heli-certificates", heli_certificates::index);
    route.get("/dashboard/heli-certificates/duty", heli_certificates::duty);
    route.get(
        "/ajax/sertifikat_heli_duty_hours.php",
        crate::http::handlers::legacy_duty_hours::heli,
    );
    route.post("/dashboard/heli-certificates/settings", heli_certificates::store);
    route.post("/dashboard/heli-certificates/{id}/update", heli_certificates::update);
    route.post(
        "/dashboard/sertifikat_heli_update_action.php",
        heli_certificates::legacy_update,
    );
    route.get("/dashboard/heli-certificates/{id}/file", heli_certificates::show);
    route.get("/dashboard/web-work-hours", attendance::index);
    route.get("/dashboard/attendance-report", attendance::report);
    route.get("/dashboard/attendance-report/export", attendance::export);
    route.get("/dashboard/laporan_absensi_export.php", attendance::legacy_export);
    route.get("/dashboard/cooperation-inputs", cooperation_inputs::index);
    route.get("/dashboard/cooperation-inputs/export", cooperation_inputs::export);
    route.get(
        "/dashboard/general_affair_kerjasama_input_export.php",
        cooperation_inputs::export,
    );
    route.post("/dashboard/cooperation-inputs", cooperation_inputs::store);
    route.post(
        "/dashboard/general_affair_kerjasama_input_action.php",
        cooperation_inputs::legacy_action,
    );
    route.post("/dashboard/cooperation-inputs/{id}/status", cooperation_inputs::update);
    route.post("/dashboard/cooperation-inputs/{id}/delete", cooperation_inputs::destroy);
    route.get(
        "/dashboard/cooperation-inputs/{id}/document",
        cooperation_inputs::document,
    );
    route.get("/dashboard/medical-services", medical_services::index);
    route.post("/dashboard/medical-services", medical_services::store);
    route.post("/dashboard/ems_services.php", medical_services::legacy_store);
    route.post("/ajax/ems_preview_price.php", medical_services::legacy_preview);
    route.post("/dashboard/medical-services/preview", medical_services::preview);
    route.post("/dashboard/medical-services/delete", medical_services::destroy);
    route.post("/dashboard/rekap_delete_bulk.php", medical_services::legacy_destroy);
    route.get("/dashboard/medical-documents", medical_documents::index);
    route.get("/dashboard/medical-documents/{id}/{key}", medical_documents::preview);
    route.post("/dashboard/medical-documents", medical_documents::store);
    route.post("/dashboard/input_dokumen_medis_action.php", medical_documents::store);
    route.get("/dashboard/medical-directory/{medic_id}/profile", medical_directory::profile);
    route.get("/dashboard/medical-directory/{medic_id}/photo", medical_directory::photo);
    route.get("/dashboard/medical-directory", medical_directory::index);
    route.get("/dashboard/medical-roster", medical_directory::legacy_roster_url);
    route.get("/dashboard/medical-records", medical_records::index);
    route.get("/dashboard/hospital-regulations", hospital_regulations::index);
    route.get(
        "/dashboard/ems-regulations",
        crate::http::handlers::ems_regulations::index,
    );
    route.post(
        "/dashboard/regulasi.php",
        crate::http::handlers::ems_regulations::legacy_combined,
    );
    route.post(
        "/dashboard/regulasi_farmasi.php",
        crate::http::handlers::ems_regulations::legacy_pharmacy,
    );
    route.post(
        "/dashboard/regulasi_medis.php",
        crate::http::handlers::ems_regulations::legacy_medical,
    );
    route.get("/dashboard/medical-regulations", medical_regulations::index);
    route.post("/dashboard/medical-regulations", medical_regulations::store);
    route.post(
        "/dashboard/medical-regulations/{id}/update",
        medical_regulations::update,
    );
    route.get("/dashboard/dispatcher", dispatcher::index);
    route.post("/dashboard/dispatcher_action.php", dispatcher::legacy_action);
    route.post("/dashboard/secretary_action.php", secretary_records::legacy_action);
    route.post("/dashboard/forensic_action.php", forensic_records::legacy_action);
    route.post("/dashboard/dispatcher/supervisor", dispatcher::supervisor);
    route.post("/dashboard/dispatcher/roster", dispatcher::roster);
    route.post("/dashboard/dispatcher/assign", dispatcher::assign);
    route.post("/dashboard/dispatcher/clear", dispatcher::clear);
    route.post("/dashboard/dispatcher/generate", dispatcher::generate);
    route.post("/dashboard/dispatcher/{id}/delete", dispatcher::destroy);
    route.get("/dashboard/dispatcher-monitoring", dispatcher_monitoring::index);
    route
        .post(
            "/dashboard/medical-center-monitoring/pull",
            medical_center_monitor::pull,
        )
        .middleware(laravel::http::middleware::Timeout::none())
        .middleware(laravel::http::middleware::Throttle::per_minute(2));
    route
        .post(
            "/dashboard/medical_center_records_monitor.php",
            medical_center_monitor::legacy_pull,
        )
        .middleware(laravel::http::middleware::Timeout::none())
        .middleware(laravel::http::middleware::Throttle::per_minute(2));
    route.get("/dashboard/medical-center-records", medical_center_records::index);
    route.get(
        "/dashboard/medical-center-records/source/{remote}",
        medical_center_records::source,
    );
    route.get("/dashboard/medical-center-monitoring", medical_center_monitor::index);
    route.post(
        "/dashboard/secretary/{kind}/{id}/attachments",
        secretary_records::attach,
    );
    route.get(
        "/dashboard/secretary/{kind}/attachments/{id}",
        secretary_records::download,
    );
    route.get(
        "/dashboard/secretary/{kind}/attachments/{id}/preview",
        secretary_records::preview,
    );
    route.post(
        "/dashboard/secretary/{kind}/attachments/{id}/delete",
        secretary_records::remove_attachment,
    );
    route.get("/dashboard/forensic/medical-create", medical_records::create_private);
    route.post("/dashboard/forensic/medical-create", medical_records::store_private);
    route.get(
        "/dashboard/forensic/medical/{record_id}",
        medical_directory::private_record,
    );
    route.get(
        "/dashboard/forensic/medical/{record_id}/documents/{kind}/{index}",
        medical_directory::private_document,
    );
    route.get(
        "/dashboard/forensic/medical-records/{record_id}/edit",
        medical_records::edit_private,
    );
    route.post(
        "/dashboard/forensic/medical-records/{record_id}/update",
        medical_records::update_private,
    );
    route.post(
        "/dashboard/forensic/medical-records/{record_id}/delete",
        medical_records::destroy_private,
    );
    route.get("/dashboard/forensic-medics", forensic_medics::index);
    route.get("/dashboard/forensic-medics/export", forensic_medics::export);
    route.get("/dashboard/forensic-medics/{id}/visum", forensic_medics::visum);
    route.get("/dashboard/forensic_medics_export.php", forensic_medics::export);
    route.get("/dashboard/forensic/{kind}", forensic_records::index);
    route.post("/dashboard/forensic/{kind}", forensic_records::store);
    route.post("/dashboard/forensic/{kind}/{id}/update", forensic_records::update);
    route.post(
        "/dashboard/forensic/{kind}/{id}/status",
        forensic_records::update_status,
    );
    route.post("/dashboard/forensic/{kind}/{id}/delete", forensic_records::destroy);
    route.post(
        "/dashboard/specialist-operations/findings/{id}/action",
        crate::http::handlers::specialist_operations::resolve_finding,
    );
    route.post(
        "/dashboard/specialist-operations/findings/{id}/report",
        crate::http::handlers::specialist_operations::report,
    );
    route.get("/dashboard/database-tools", database_tools::index);
    route.get("/dashboard/database-tools/backups/{name}", database_tools::download);
    route
        .post("/dashboard/database_tools.php", database_tools::legacy_restore)
        .middleware(laravel::http::middleware::LimitUploads::megabytes(512))
        .middleware(laravel::http::middleware::Timeout::none())
        .middleware(laravel::http::middleware::Throttle::per_minute(2));
    route
        .get("/dashboard/database-tools/export", database_tools::export)
        .middleware(laravel::http::middleware::Timeout::none());
    route
        .get("/dashboard/database-tools/export-sql", database_tools::export_sql)
        .middleware(laravel::http::middleware::Timeout::none());
    route
        .post("/dashboard/database-tools/restore", database_tools::restore)
        .middleware(laravel::http::middleware::LimitUploads::megabytes(512))
        .middleware(laravel::http::middleware::Timeout::none())
        .middleware(laravel::http::middleware::Throttle::per_minute(2));
    route.get("/dashboard/deployment-monitoring", operations::deployment);
    route.get("/dashboard/storage-audit", operations::storage);
    route.post("/dashboard/storage_audit.php", operations::legacy_storage_action);
    route.post("/dashboard/storage-audit/delete", operations::remove_file);
    route
        .post("/dashboard/storage-audit/delete-files", operations::remove_files)
        .middleware(laravel::http::middleware::Timeout::none())
        .middleware(laravel::http::middleware::Throttle::per_minute(2));
    route.get("/dashboard/letter-monitoring", letter_registry::monitoring);
    route.get("/dashboard/letter-registry", letter_registry::index);
    route.post("/dashboard/surat_menyurat_action.php", letter_registry::legacy_action);
    route.get("/dashboard/letter-code", letter_code_previews::index);
    route.get("/ajax/generate_surat_code.php", letter_code_previews::legacy);
    route.post("/ajax/generate_surat_code.php", letter_code_previews::legacy);
    route.post(
        "/dashboard/letter-attachments/{kind}/{id}/restore",
        letter_attachment_restorations::store,
    );
    route.post("/dashboard/letter-registry", letter_registry::store);
    route.post("/dashboard/letter-registry/{id}/update", letter_registry::update);
    route.post("/dashboard/letter-registry/{id}/read", letter_registry::read);
    route.post(
        "/dashboard/letter-registry/{kind}/{id}/delete",
        letter_registry::destroy,
    );
    route.post(
        "/dashboard/letter-registry/{kind}/{id}/attachments",
        letter_registry::upload,
    );
    route.post(
        "/dashboard/letter-registry/{kind}/{parent}/attachments/{id}/delete",
        letter_registry::remove_attachment,
    );
    route.get(
        "/dashboard/letter-registry/{kind}/{parent}/attachments/{id}",
        letter_registry::download,
    );
    route.post("/ajax/ai_queue_work.php", ai_queue::work);
    route.post("/ajax/ai_queue_submit.php", ai_queue::submit);
    route.get("/ajax/ai_queue_status.php", ai_queue::status);
    route.get("/ajax/ai_usage_queue_status.php", ai_queue::monitor);
    route.get("/dashboard/ai_queue_wait.php", ai_queue::wait);
    route.get("/dashboard/ai-usage", ai_monitoring::usage);
    route.get("/dashboard/roxy-monitoring", ai_monitoring::conversations);
    route.get("/dashboard/roxy-monitoring/{id}", ai_monitoring::conversation);
    route.get("/dashboard/ai-settings", ai_settings::index);
    route.post("/dashboard/ai_settings_action.php", ai_settings::legacy_action);
    route.post(
        "/dashboard/ai_settings_personal_action.php",
        ai_settings::personal_legacy,
    );
    route.post("/dashboard/ai-settings", ai_settings::update);
    route.post("/dashboard/ai-settings/connection-test", ai_settings::test_connection);
    route.get("/dashboard/roxy-chat", roxy_chat::index);
    route
        .get("/ajax/roxy_conversations.php", roxy_chat::legacy_index)
        .middleware(laravel::http::middleware::Throttle::per_minute(60));
    route
        .post("/ajax/roxy_conversations.php", roxy_chat::legacy_action)
        .middleware(laravel::http::middleware::Throttle::per_minute(60));
    route
        .post("/actions/roxy_chat_action.php", roxy_chat::legacy_send)
        .middleware(laravel::http::middleware::Throttle::per_minute(20));
    route
        .post("/dashboard/roxy-chat", roxy_chat::send)
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route.get("/dashboard/roxy-chat/{id}", roxy_chat::messages);
    route.post("/dashboard/roxy-chat/history/delete", roxy_chat::destroy_all);
    route.post("/dashboard/roxy-chat/{id}/delete", roxy_chat::destroy);
    route.post("/dashboard/roxy-chat/messages/{id}/correction", roxy_corrections::store);
    route.post("/actions/roxy_correction_action.php", roxy_corrections::legacy_store);
    route.post(
        "/actions/roxy_correction_review_action.php",
        roxy_corrections::legacy_review,
    );
    route.get("/dashboard/roxy-corrections", roxy_corrections::index);
    route.post("/dashboard/roxy-corrections/{id}/review", roxy_corrections::update);
    route.get("/dashboard/roxy-knowledge", roxy_knowledge::index);
    route.post("/dashboard/roxy-knowledge", roxy_knowledge::store);
    route.post("/dashboard/ai_assistant_knowledge.php", roxy_knowledge::legacy_action);
    route.post("/dashboard/roxy-knowledge/{id}/update", roxy_knowledge::update);
    route.post("/dashboard/roxy-knowledge/{id}/delete", roxy_knowledge::destroy);
    route.get("/dashboard/forensic-access", forensic_access::index);
    route.post(
        "/dashboard/forensic_private_access_action.php",
        forensic_access::legacy_action,
    );
    route.post("/dashboard/forensic-access", forensic_access::store);
    route.post("/dashboard/forensic-access/{id}/delete", forensic_access::destroy);
    route.get("/dashboard/secretary/{kind}", secretary_records::index);
    route.post("/dashboard/secretary/{kind}", secretary_records::store);
    route.post("/dashboard/secretary/{kind}/{id}/update", secretary_records::update);
    route.post("/dashboard/secretary/{kind}/{id}/delete", secretary_records::destroy);
    route.get("/dashboard/candidates", recruitment_candidates::medical);
    route.post("/dashboard/candidates.php", candidate_interviews::legacy_action);
    route.get("/dashboard/candidates/export", recruitment_candidates::medical_export);
    route.get(
        "/dashboard/candidates_export.php",
        recruitment_candidates::legacy_export,
    );
    route.get(
        "/dashboard/assistant-manager-candidates/export",
        recruitment_candidates::assistant_export,
    );
    route.get(
        "/dashboard/candidate_decision.php",
        candidate_interviews::legacy_decision_page,
    );
    route.post(
        "/dashboard/candidate_decision.php",
        candidate_interviews::legacy_decision,
    );
    route.get("/dashboard/candidate-interviews/{id}", candidate_interviews::show);
    route.get(
        "/dashboard/candidate-decisions/{id}",
        candidate_interviews::decision_page,
    );
    route.post(
        "/dashboard/candidate-decisions/{id}",
        candidate_interviews::store_decision,
    );
    route.post(
        "/dashboard/candidate-decisions/{id}/lock",
        candidate_interviews::lock_for_decision,
    );
    route.post(
        "/dashboard/candidate_interview_multi.php",
        candidate_interviews::legacy_interview_action,
    );
    route.get("/dashboard/candidate-details/{id}", candidate_interviews::detail);
    route.get("/dashboard/candidate-documents/{id}", candidate_interviews::document);
    route.get(
        "/dashboard/candidate-interviews/{id}/account-documents/{kind}",
        candidate_interviews::account_document,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/summary",
        candidate_interviews::prepare_summary,
    );
    route.post(
        "/dashboard/candidate-details/{id}/summary",
        candidate_interviews::regenerate_summary,
    );
    route.post(
        "/dashboard/candidate-details/{id}/audit",
        candidate_interviews::regenerate_detail_audit,
    );
    route.post(
        "/dashboard/candidate_detail.php",
        candidate_interviews::legacy_detail_action,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/audit",
        candidate_interviews::prepare_audit,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/regenerate",
        candidate_interviews::regenerate,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/prepare",
        candidate_interviews::prepare,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/scores",
        candidate_interviews::update,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/finish",
        candidate_interviews::finish,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/decision",
        candidate_interviews::decision,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/reset",
        candidate_interviews::reset,
    );
    route.post(
        "/dashboard/candidate-interviews/{id}/remove-reviewer",
        candidate_interviews::remove_reviewer,
    );
    route.post("/dashboard/candidates/{id}/delete", candidate_interviews::destroy);
    route.get(
        "/dashboard/assistant-manager-candidates",
        recruitment_candidates::assistant,
    );
    route.post(
        "/dashboard/assistant_manager_candidates.php",
        recruitment_candidates::assistant_legacy,
    );
    route.post("/dashboard/candidates/portal", recruitment_candidates::medical_portal);
    route.post(
        "/dashboard/assistant-manager-candidates/portal",
        recruitment_candidates::assistant_portal,
    );
    route.post(
        "/dashboard/candidates/{id}/override",
        recruitment_candidates::override_medical,
    );
    route.post(
        "/dashboard/candidates/{id}/override-rejection",
        recruitment_candidates::override_rejection,
    );
    route.post(
        "/dashboard/candidates/{id}/decision",
        recruitment_candidates::medical_decision,
    );
    route.post(
        "/dashboard/assistant-manager-candidates/{id}/decision",
        recruitment_candidates::assistant_decision,
    );
    route.get("/dashboard/user-management", user_management::index);
    route.post(
        "/dashboard/user-management/identity-duty-audits",
        identity_duty_audits::store,
    );
    route.post("/dashboard/manage_users_action.php", user_management::legacy_action);
    route.get("/dashboard/user-management/export", user_management::export);
    route.get("/dashboard/manage_users_export.php", user_management::legacy_export);
    route.get(
        "/dashboard/user-management/{id}/documents/{name}",
        user_management::document,
    );
    route.post(
        "/dashboard/user-management/{id}/documents/{name}/recover",
        user_management::recover_document,
    );
    route.post("/dashboard/user-management", user_management::store);
    route.post("/dashboard/user-management/{id}/update", user_management::update);
    route.post("/dashboard/user-management/{id}/lifecycle", user_management::lifecycle);
    route.post("/dashboard/user-management/{id}/delete", user_management::destroy);
    route.get("/dashboard/validasi_action.php", user_validations::legacy);
    route.get("/dashboard/user-validations", user_validations::index);
    route.post("/dashboard/user-validations/{id}", user_validations::update);
    route
        .get("/ajax/document_search.php", document_library::search)
        .middleware(laravel::http::middleware::Throttle::per_minute(40));
    route.get("/dashboard/documents", document_library::index);
    route.get("/dashboard/document-management", document_management::index);
    route.post(
        "/dashboard/document_manage_action.php",
        document_management::legacy_action,
    );
    route.post("/dashboard/document-management", document_management::store);
    route.post(
        "/dashboard/document-management/{id}/extract",
        document_management::extract_text,
    );
    route.post(
        "/dashboard/document-management/{id}/update",
        document_management::update,
    );
    route.post(
        "/dashboard/document-management/{id}/delete",
        document_management::destroy,
    );
    route.post(
        "/dashboard/document-management/folders",
        document_management::create_folder,
    );
    route.post(
        "/dashboard/document-management/folders/{id}/rename",
        document_management::rename_folder,
    );
    route.post(
        "/dashboard/document-management/folders/{id}/move",
        document_management::move_folder,
    );
    route.post(
        "/dashboard/document-management/folders/{id}/delete",
        document_management::delete_folder,
    );
    route.get("/dashboard/documents/{id}", document_library::show);
    route.get("/dashboard/documents/{id}/file", document_library::file);
    route.get("/dashboard/api-controls", api_controls::index);
    route.post("/dashboard/api-controls", api_controls::update);
    route.post("/dashboard/api-controls/connection", api_controls::connection);
    route.post("/dashboard/api_controls.php", api_controls::legacy_update);
    route.get("/dashboard/ocr-api-status", ocr_api_status::index);
    route.post("/dashboard/ocr-api-status", ocr_api_status::store);
    route.post("/dashboard/ocr_api_status.php", ocr_api_status::legacy_action);
    route.post("/dashboard/ocr-api-status/{id}/toggle", ocr_api_status::update);
    route.post("/dashboard/ocr-api-status/test-enabled", ocr_api_status::test_enabled);
    route.post("/dashboard/ocr-api-status/{id}/test", ocr_api_status::test);
    route.post("/dashboard/ocr-api-status/{id}/usage", ocr_api_status::usage);
    route.post("/dashboard/ocr-api-status/{id}/replace", ocr_api_status::replace);
    route.post("/dashboard/ocr-api-status/{id}/delete", ocr_api_status::destroy);
    route.get("/dashboard/plastic-surgeries", plastic_surgeries::index);
    route.get(
        "/dashboard/operasi_plastik_action.php",
        plastic_surgeries::legacy_review,
    );
    route.post(
        "/dashboard/operasi_plastik_action.php",
        plastic_surgeries::legacy_action,
    );
    route.post("/dashboard/plastic-surgeries", plastic_surgeries::store);
    route.post("/dashboard/plastic-surgeries/{id}/review", plastic_surgeries::update);
    route.get("/dashboard/training-groups", training_groups::index);
    route.get("/dashboard/training-groups/export", training_groups::export);
    route.get("/dashboard/user-availability", user_availability::index);
    route.post(
        "/actions/toggle_user_availability.php",
        user_availability::legacy_toggle,
    );
    route.post("/dashboard/training-groups", training_groups::store);
    route.post(
        "/dashboard/training_group_generator.php",
        training_groups::legacy_action,
    );
    route.post("/dashboard/training-groups/close", training_groups::close);
    route.post("/dashboard/training-groups/presence", training_groups::presence);
    route.get("/dashboard/pharmacy-billing-audit", pharmacy_audits::index);
    route.post("/dashboard/pharmacy-billing-audit", pharmacy_audits::store);
    route.post("/dashboard/farmasi_billing_audit.php", pharmacy_audits::legacy_store);
    route.get(
        "/dashboard/pharmacy-billing-audit/review-detail",
        pharmacy_audits::review_detail,
    );
    route.get("/dashboard/pharmacy-billing-audit/duty", pharmacy_audits::duty);
    route.get(
        "/ajax/farmasi_audit_duty_hours.php",
        crate::http::handlers::legacy_duty_hours::pharmacy,
    );
    route.get(
        "/dashboard/pharmacy-billing-audit/transactions",
        pharmacy_audits::transactions,
    );
    route.get("/actions/get_activities.php", activity_feed::legacy);
    route.get("/actions/get_online_medics.php", pharmacy_summary::legacy_online_medics);
    route.get("/actions/get_farmasi_settings.php", pharmacy_summary::legacy_settings);
    route.post(
        "/actions/save_farmasi_settings.php",
        pharmacy_summary::legacy_save_settings,
    );
    route.post(
        "/actions/force_offline_medis.php",
        pharmacy_summary::legacy_force_offline,
    );
    route.get(
        "/actions/check_farmasi_duty_limits.php",
        pharmacy_summary::legacy_duty_limits,
    );
    route.post(
        "/actions/auto_offline_farmasi.php",
        pharmacy_summary::legacy_auto_offline,
    );
    route.post("/actions/heartbeat.php", pharmacy_summary::legacy_heartbeat);
    route.post(
        "/actions/ping_farmasi_activity.php",
        pharmacy_summary::legacy_activity_ping,
    );
    route.post(
        "/actions/toggle_farmasi_status.php",
        pharmacy_summary::legacy_toggle_presence,
    );
    route.post(
        "/actions/confirm_farmasi_online.php",
        pharmacy_summary::legacy_confirm_presence,
    );
    route.post(
        "/actions/set_farmasi_offline.php",
        pharmacy_summary::legacy_offline_presence,
    );
    route.get(
        "/actions/get_farmasi_status.php",
        pharmacy_summary::legacy_presence_status,
    );
    route.get("/actions/get_farmasi_deadline.php", pharmacy_summary::legacy_deadline);
    route.get(
        "/actions/check_farmasi_notif.php",
        pharmacy_summary::legacy_presence_notification,
    );
    route.get("/actions/get_fairness_status.php", pharmacy_summary::legacy_fairness);
    route.get("/actions/get_global_cooldown.php", pharmacy_summary::legacy_cooldown);
    route.get("/dashboard/pharmacy-summary", pharmacy_summary::index);
    route.get("/dashboard/pharmacy-summary/export", pharmacy_summary::export);
    route.get("/actions/export_rekap_farmasi.php", pharmacy_summary::legacy_export);
    route.get("/dashboard/pharmacy-packages", pharmacy_packages::index);
    route.post("/dashboard/pharmacy-packages", pharmacy_packages::store);
    route.post("/dashboard/pharmacy-packages/{id}/update", pharmacy_packages::update);
    route.post(
        "/dashboard/leave-monitoring/{id}/return",
        leave_monitoring::return_to_work,
    );
    route.post("/dashboard/leave-history/{id}/status", leave_monitoring::update_history);
    route.post(
        "/dashboard/resign-history/{id}/status",
        leave_monitoring::update_resign_status,
    );
    route.post("/dashboard/disciplinary-reductions", manual_reductions::store);
    route.post(
        "/dashboard/disciplinary-reductions/{id}/delete",
        manual_reductions::destroy,
    );
    route.get("/dashboard/announcements", announcements::index);
    route.post("/dashboard/announcements", announcements::store);
    route.post("/dashboard/announcement_manage_action.php", announcements::legacy);
    route.post("/dashboard/announcements/{id}/toggle", announcements::toggle);
    route.post("/dashboard/announcements/{id}/delete", announcements::destroy);
    route.post("/dashboard/announcements/{id}/dismiss", announcements::dismiss);
    route.get("/dashboard/disciplinary-cases", disciplinary_cases::index);
    route.post("/dashboard/disciplinary-cases", disciplinary_cases::store);
    route.post(
        "/dashboard/disciplinary-cases/{id}/decision",
        disciplinary_cases::decision,
    );
    route.post("/dashboard/disciplinary-cases/{id}/status", disciplinary_cases::status);
    route.post(
        "/dashboard/disciplinary-cases/{id}/points",
        disciplinary_cases::adjust_points,
    );
    route.post(
        "/dashboard/disciplinary_committee_action.php",
        disciplinary_cases::legacy_review,
    );
    route.post("/dashboard/disciplinary-cases/{id}/delete", disciplinary_cases::destroy);
    route.get(
        "/dashboard/disciplinary-cases/attachments/{id}",
        disciplinary_cases::attachment,
    );
    route.get("/dashboard/warning-letters", warning_letters::index);
    route.post("/dashboard/warning-letters", warning_letters::store);
    route.post("/dashboard/warning-letters/{id}/update", warning_letters::update);
    route.post("/dashboard/warning-letters/{id}/delete", warning_letters::destroy);
    route.get(
        "/dashboard/warning-letters/attachments/{id}",
        warning_letters::attachment,
    );
    route.get("/dashboard/cooperation-history", cooperation_history::index);
    route.get("/dashboard/cooperation-history/export", cooperation_history::export);
    route.get(
        "/dashboard/general_affair_kerjasama_history_export.php",
        cooperation_history::export,
    );
    route.get("/dashboard/cooperation-settings", cooperation_settings::index);
    route.post(
        "/dashboard/general_affair_kerjasama_action.php",
        cooperation_settings::legacy_action,
    );
    route.post("/dashboard/cooperation-settings", cooperation_settings::store);
    route.post("/dashboard/cooperation-settings/{id}", cooperation_settings::update);
    route.post(
        "/dashboard/cooperation-settings/{id}/status",
        cooperation_settings::toggle,
    );
    route.post(
        "/dashboard/cooperation-settings/{id}/delete",
        cooperation_settings::destroy,
    );
    route.get("/dashboard/reduction-requests", reduction_requests::index);
    route.post("/dashboard/reduction-requests", reduction_requests::store);
    route.post(
        "/dashboard/disciplinary_point_reduction_request_action.php",
        reduction_requests::legacy,
    );
    route.get("/dashboard/reduction-settings", reduction_settings::index);
    route.post("/dashboard/reduction-settings", reduction_settings::update);
    route.post(
        "/dashboard/disciplinary_medical_reduction_settings_action.php",
        reduction_settings::legacy_update,
    );
    route.get("/dashboard/reduction-reviews", reduction_reviews::index);
    route.post("/dashboard/reduction-reviews/{id}/decision", reduction_reviews::decide);
    route.get("/dashboard/spreadsheet-settings", spreadsheet_settings::index);
    route.post("/dashboard/spreadsheet-settings", spreadsheet_settings::update);
    route.post("/dashboard/setting_spreadsheet.php", spreadsheet_settings::update);
    route.post(
        "/dashboard/spreadsheet-settings/synchronize",
        spreadsheet_settings::synchronize,
    );
    route.get("/dashboard/sync_from_sheet.php", spreadsheet_settings::legacy_sync);
    route.post("/dashboard/sync_from_sheet.php", spreadsheet_settings::synchronize);
    route.get("/dashboard/organization-structure", organization_structure::index);
    route.get("/dashboard/organization-structure/pdf", organization_structure::pdf);
    route.get("/dashboard/emt-doj", emt_doj::index);
    route.post("/dashboard/emt_doj_action.php", emt_doj::legacy_action);
    route.post("/dashboard/emt-doj", emt_doj::store);
    route.post("/dashboard/emt-doj/{id}", emt_doj::update);
    route.post("/dashboard/emt-doj/{id}/delete", emt_doj::destroy);
    route.post("/dashboard/emt-doj/deliveries", emt_doj::deliver);
    route.post("/dashboard/emt-doj/deliveries/{id}/delete", emt_doj::destroy_delivery);
    route.get("/dashboard/event-registration", event_registrations::index);
    route.post("/dashboard/event-registration", event_registrations::store);
    route.post("/dashboard/event_registration_action.php", event_registrations::store);
    route.get("/dashboard/events", events::index);
    route.post("/dashboard/events", events::store);
    route.post("/dashboard/events/{id}/update", events::update);
    route.post("/dashboard/events/{id}/delete", events::destroy);
    route.post("/dashboard/event_action.php", events::legacy_save);
    route.post("/dashboard/event_delete.php", events::legacy_delete);
    route.get("/dashboard/events/{id}/participants", events::participants);
    route.post("/dashboard/events/{id}/groups", events::generate_groups);
    route.post("/dashboard/event_participants.php", events::legacy_groups);
    route.get("/dashboard/disciplinary-indications", disciplinary_indications::index);
    route.post("/dashboard/disciplinary-indications", disciplinary_indications::store);
    route.post(
        "/dashboard/disciplinary-indications/{id}/update",
        disciplinary_indications::update,
    );
    route.post(
        "/dashboard/disciplinary-indications/{id}/delete",
        disciplinary_indications::destroy,
    );
    route.get("/dashboard/disciplinary-monitor", disciplinary_monitor::index);
    route.get("/ajax/secretary_file_preview.php", attachment_previews::secretary);
    route.get(
        "/ajax/search_private_medical_records.php",
        crate::http::handlers::forensic_records::search_private_medical,
    );
    route.get("/ajax/secure_file.php", secure_files::show);
    route.get(
        "/ajax/secretary_file_preview.php/file",
        attachment_previews::secretary_file,
    );
    route.get("/ajax/disciplinary_file_preview.php", attachment_previews::disciplinary);
    route.get(
        "/ajax/disciplinary_file_preview.php/file",
        attachment_previews::disciplinary_file,
    );
    route.get(
        "/dashboard/disciplinary-preview/{kind}/{id}",
        disciplinary_monitor::preview,
    );
    route.get(
        "/dashboard/disciplinary-preview/{kind}/{id}/file",
        disciplinary_monitor::preview_file,
    );
    route.get(
        "/dashboard/disciplinary-monitor/attachments/{kind}/{id}",
        disciplinary_monitor::attachment,
    );
    route.get("/dashboard/salaries", salaries::index);
    route.get("/dashboard/payroll-summary", salaries::summary);
    route.get("/dashboard/salaries/duty", salaries::duty);
    route.get(
        "/ajax/gaji_duty_hours.php",
        crate::http::handlers::legacy_duty_hours::salary,
    );
    route.post("/dashboard/salaries/generate", salaries::generate);
    route.post("/dashboard/salaries/{id}/pay", salaries::pay);
    route.post("/dashboard/gaji_generate_manual.php", salaries::generate);
    route.post("/dashboard/gaji_pay_process.php", salaries::legacy_payment);
    route.post("/dashboard/gaji_action.php", salaries::legacy_action);
    route.get("/dashboard/leave-monitoring", leave_monitoring::index);
    route.post(
        "/dashboard/tracking_cuti_resign_action.php",
        leave_monitoring::legacy_return,
    );
    route.get("/dashboard/leave-history", leave_monitoring::history);
    route.get("/dashboard/leave-requests", leave_requests::index);
    route.post(
        "/dashboard/pengajuan_cuti_resign_action.php",
        leave_requests::legacy_action,
    );
    route.get(
        "/dashboard/pengajuan_cuti_resign_action.php",
        leave_requests::legacy_detail,
    );
    route.post("/dashboard/leave-requests/leave", leave_requests::leave);
    route.post("/dashboard/leave-requests/resign", leave_requests::resign);
    route.post("/dashboard/leave-requests/{kind}/{id}/decision", leave_requests::decide);
    route.get("/dashboard/specialist-assessments", specialist_authorities::assessments);
    route.post(
        "/dashboard/specialist_medical_authority_action.php",
        specialist_authorities::legacy_action,
    );
    route.post(
        "/dashboard/specialist-assessments",
        specialist_authorities::store_assessment,
    );
    route.get(
        "/dashboard/specialist-authorizations",
        specialist_authorities::authorizations,
    );
    route.post(
        "/dashboard/specialist-authorizations",
        specialist_authorities::store_authorization,
    );
    route.post(
        "/dashboard/specialist_operation_validation_action.php",
        specialist_operations::legacy_action,
    );
    route.get("/dashboard/specialist-operations", specialist_operations::index);
    route.get("/dashboard/specialist-operations/export", specialist_operations::export);
    route.get(
        "/dashboard/specialist_operation_recap_export.php",
        specialist_operations::legacy_export,
    );
    route.get(
        "/dashboard/specialist_operation_records.php",
        specialist_operations::legacy_records,
    );
    route.get(
        "/dashboard/specialist-operations/source-medics/{medic}",
        specialist_operations::source_records,
    );
    route.get(
        "/dashboard/specialist-operations/medics/{medic}",
        specialist_operations::records,
    );
    route.get("/dashboard/specialist-medics", specialist_medics::index);
    route.get("/dashboard/specialist-medics/export", specialist_medics::export);
    route.get(
        "/dashboard/specialist-medics/documents/{row}/{document}",
        specialist_medics::document_preview,
    );
    route.get(
        "/dashboard/specialist-medics/documents/{row}/{document}/file",
        specialist_medics::document_file,
    );
    route.get(
        "/dashboard/specialist_medics_export.php",
        specialist_medics::legacy_export,
    );
    route.get("/dashboard/specialist-training", specialist_training::index);
    route.post("/dashboard/specialist-training", specialist_training::store);
    route.get("/dashboard/promotion-requests", promotion_requests::index);
    route.post(
        "/dashboard/promotion-requests",
        crate::http::handlers::promotion_applications::store,
    );
    route.post(
        "/dashboard/pengajuan_jabatan_action.php",
        crate::http::handlers::promotion_applications::legacy_store,
    );
    route.get("/dashboard/promotion-reviews", promotion_requests::review);
    route.get("/dashboard/promotion-requests/{id}", promotion_requests::show);
    route.post("/dashboard/promotion-requests/{id}/delete", promotion_requests::destroy);
    route.post(
        "/dashboard/promotion-requests/{id}/decision",
        promotion_requests::decision,
    );
    route.post(
        "/dashboard/review_pengajuan_jabatan_action.php",
        promotion_requests::legacy_review,
    );
    route.get("/dashboard/promotion-requirements", promotion_requirements::index);
    route.post("/dashboard/promotion-requirements", promotion_requirements::update);
    route.post(
        "/dashboard/persyaratan_jabatan_action.php",
        promotion_requirements::legacy_update,
    );
    route.get("/dashboard/reimbursements", reimbursements::index);
    route.post("/dashboard/reimbursements", reimbursements::store);
    route.post("/dashboard/reimbursement_action.php", reimbursements::legacy_store);
    route.post("/dashboard/reimbursements/{id}/pay", reimbursements::pay);
    route.post("/dashboard/reimbursements/{id}/delete", reimbursements::destroy);
    route.post("/dashboard/reimbursement_pay.php", reimbursements::legacy_pay);
    route.post("/dashboard/reimbursement_delete.php", reimbursements::legacy_delete);
    route.get("/dashboard/reimbursements/{id}/receipt", reimbursements::receipt);
    route.get("/dashboard/restaurant-consumptions", restaurant_consumptions::index);
    route.get(
        "/dashboard/restaurant-consumptions/export",
        restaurant_consumptions::export,
    );
    route.get(
        "/dashboard/restaurant_consumption_export.php",
        restaurant_consumptions::export,
    );
    route.post(
        "/dashboard/restaurant-consumptions/bulk",
        restaurant_consumptions::bulk_action,
    );
    route.post("/dashboard/restaurant-consumptions", restaurant_consumptions::store);
    route.post(
        "/dashboard/restaurant_consumption_action.php",
        restaurant_consumptions::legacy_action,
    );
    route.post(
        "/dashboard/restaurant-consumptions/{id}/update",
        restaurant_consumptions::update,
    );
    route.post(
        "/dashboard/restaurant-consumptions/{id}/action",
        restaurant_consumptions::action,
    );
    route.get(
        "/dashboard/restaurant-consumptions/{id}/file",
        restaurant_consumptions::file,
    );
    route.get("/dashboard/restaurant-settings", restaurant_settings::index);
    route.post(
        "/dashboard/restaurant_settings_action.php",
        restaurant_settings::legacy_action,
    );
    route.post(
        "/dashboard/restaurant-settings/{id}/toggle",
        restaurant_settings::toggle,
    );
    route.post(
        "/dashboard/restaurant-settings/{id}/delete",
        restaurant_settings::destroy,
    );
    route.post("/dashboard/restaurant-settings", restaurant_settings::store);
    route.post(
        "/dashboard/restaurant-settings/{id}/update",
        restaurant_settings::update,
    );
    route.get("/dashboard/consumer-blacklist", consumer_blacklist::index);
    route.post("/dashboard/consumer-blacklist", consumer_blacklist::store);
    route.post("/dashboard/blacklist_names.php", consumer_blacklist::legacy_action);
    route.post("/dashboard/consumer-blacklist/{id}/update", consumer_blacklist::update);
    route.post("/dashboard/consumer-blacklist/{id}/state", consumer_blacklist::state);
    route.get("/dashboard/consumers", consumers::index);
    route.get("/dashboard/consumers/missing-profiles", consumers::missing_profiles);
    route.post("/dashboard/consumers/missing-profiles/check", consumers::check_missing);
    route.post("/dashboard/consumers/sync-profiles", consumers::sync_profiles);
    route.post("/dashboard/consumers/mdt-profile", consumers::sync_visible_profile);
    route.get("/dashboard/consumers/import-template", consumer_transactions::template);
    route.get(
        "/actions/download_import_sales_template.php",
        consumer_transactions::legacy_template,
    );
    route.post("/actions/import_sales_excel.php", consumer_transactions::legacy_import);
    route.get(
        "/actions/search_medic.php",
        crate::http::handlers::staff_search::legacy_medics,
    );
    route.post("/dashboard/konsumen.php", consumer_transactions::legacy_manual);
    route.post("/dashboard/consumers/manual", consumer_transactions::manual);
    route.post("/dashboard/consumers/import", consumer_transactions::import);
    route.post(
        "/actions/koreksi_nama_konsumen.php",
        consumer_transactions::legacy_name_correction,
    );
    route.post(
        "/dashboard/consumers/name-correction",
        consumer_transactions::correct_name,
    );
    route.get("/dashboard/medical-ranking", rankings::index);
    route.get("/dashboard/police-partnership", police_partnerships::index);
    route.post("/dashboard/police-partnership", police_partnerships::store);
    route.post(
        "/dashboard/police-partnership/{id}/delete",
        police_partnerships::destroy,
    );
    route.post(
        "/dashboard/police_partnership_action.php",
        police_partnerships::legacy_action,
    );
    route.get("/dashboard/police-partnership/recap", police_partnerships::recap);
    route.get("/dashboard/police_partnership_recap.php", police_partnerships::recap);
    route.get(
        "/dashboard/police-partnership/recap/export",
        police_partnerships::export,
    );
    route.get(
        "/dashboard/police_partnership_recap_export.php",
        police_partnerships::export,
    );
    route.get(
        "/dashboard/police-partnership/recap/{input_by_user_id}/details",
        police_partnerships::details,
    );
    route.post(
        "/dashboard/police-partnership/recap/pricing",
        police_partnerships::update_pricing,
    );
    route.post("/dashboard/police-partnership/recap/payment", police_partnerships::pay);
    route.post(
        "/dashboard/police_partnership_pay_process.php",
        police_partnerships::legacy_pay,
    );
    route.get("/dashboard/police-partnership/users", police_partnerships::user_search);
    route.get("/dashboard/pharmacy-summary/presence", pharmacy_summary::presence);
    route.get(
        "/dashboard/pharmacy-summary/monthly-duty",
        pharmacy_summary::monthly_duty,
    );
    route.get(
        "/ajax/farmasi_monthly_duty.php",
        crate::http::handlers::legacy_duty_hours::pharmacy_monthly,
    );
    route.post("/dashboard/pharmacy-summary/status", pharmacy_summary::status);
    route.post("/dashboard/pharmacy-summary/heartbeat", pharmacy_summary::heartbeat);
    route.post(
        "/dashboard/pharmacy-summary/settings",
        pharmacy_summary::update_settings,
    );
    route.post(
        "/dashboard/pharmacy-summary/{target_user_id}/force-offline",
        pharmacy_summary::force_offline,
    );
    route.get(
        "/dashboard/pharmacy-summary/buyers",
        pharmacy_summary::buyer_suggestions,
    );
    route.get("/dashboard/pharmacy-summary/eligibility", pharmacy_summary::eligibility);
    route.post("/dashboard/pharmacy-summary/daily-advice", pharmacy_summary::daily_advice::store);
    route.post("/dashboard/pharmacy-summary/mdt-personal", consumers::personal_profile);
    route.post("/dashboard/pharmacy-summary/mdt-request", pharmacy_summary::mdt_request);
    route.post("/dashboard/consumers/mdt-next", pharmacy_summary::mdt_next);
    route.post("/dashboard/pharmacy-summary/identity-ocr", identity_ocr::store);
    route.get("/dashboard/ocr-test", identity_ocr::test_page);
    route.get("/dashboard/tesseract_test.php", identity_ocr::test_page);
    route.get("/dashboard/identity-scanner", identity_records::index);
    route.get("/dashboard/identity-scanner/{citizen}", identity_records::show);
    route.get(
        "/dashboard/identity-scanner-images/{id}",
        identity_records::scanner_image,
    );
    route.get("/dashboard/identity-details", identity_records::detail);
    route.get("/ajax/get_identity_detail.php", identity_records::legacy_detail);
    route.get("/dashboard/identity-details/{id}/image", identity_records::detail_image);
    route.post("/dashboard/identity-scanner", identity_records::store);
    route.post("/dashboard/identity_test.php", identity_records::legacy_action);
    route.post("/dashboard/pharmacy-summary", pharmacy_summary::store);
    route.post("/dashboard/rekap_farmasi.php", pharmacy_summary::legacy_action);
    route.post("/dashboard/rekap_farmasi_v2.php", pharmacy_summary::legacy_action);
    route.post(
        "/dashboard/pharmacy-summary/{transaction_id}/update",
        pharmacy_summary::update,
    );
    route.post(
        "/dashboard/pharmacy-summary/{transaction_id}/delete",
        pharmacy_summary::destroy,
    );
    route.post(
        "/dashboard/pharmacy-summary/bulk-delete",
        pharmacy_summary::bulk_destroy,
    );
    route.post(
        "/notifications/{notification_id}/read",
        pharmacy_summary::mark_notification_read,
    );
    route.post(
        "/notifications/{notification_id}/delete",
        pharmacy_summary::delete_notification,
    );
    route.get("/celebrations", celebrations::index);
    route.post("/celebrations/anniversaries/{id}", celebrations::store);
    route
        .get("/actions/birthday_notices.php", celebrations::legacy_birthdays)
        .middleware(laravel::http::middleware::Throttle::per_minute(20));
    route
        .get(
            "/actions/work_anniversary_notices.php",
            celebrations::legacy_anniversaries,
        )
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route
        .post(
            "/actions/work_anniversary_notices.php",
            celebrations::legacy_generate_anniversary,
        )
        .middleware(laravel::http::middleware::Throttle::per_minute(10));
    route.post("/notifications/push-subscription", web_push::store);
    route.post("/actions/save_push_subscription.php", web_push::legacy_store);
    route.post("/notifications/push-subscription/remove", web_push::destroy);
    route.get("/notifications", notifications::index);
    route.get("/actions/get_inbox.php", notifications::legacy_index);
    route.post("/actions/read_inbox.php", notifications::legacy_read);
    route.post("/actions/delete_inbox.php", notifications::legacy_delete);
    route.get("/notifications/items/{kind}/{id}", notifications::detail);
    route.get(
        "/notifications/items/{kind}/{id}/attachments/{attachment_id}",
        notifications::attachment,
    );
    route.post("/notifications/items/{kind}/{id}/read", notifications::read);
    route.post("/notifications/items/{kind}/{id}/delete", notifications::destroy);
    route.post("/notifications/read-all", notifications::read_all);
    route.post("/notifications/delete-all", notifications::destroy_all);
    route.get("/dashboard/medical-records/create", medical_records::create);
    route.get("/dashboard/medical-records/source", medical_record_sources::index);
    route.get(
        "/dashboard/medical-records/source/{source_id}",
        medical_record_sources::show,
    );
    route.get(
        "/dashboard/medical-records/source/{source_id}/documents/{index}",
        medical_record_sources::document,
    );
    route.post(
        "/dashboard/medical-records/source/{source_id}/documents/{index}/restore",
        medical_record_sources::restore,
    );
    route.get("/dashboard/medical-records/{record_id}/edit", medical_records::edit);
    route.post("/dashboard/medical-records", medical_records::store);
    route.post("/dashboard/rekam_medis_action.php", medical_records::legacy_store);
    route.post("/dashboard/rekam_medis_edit_action.php", medical_records::legacy_update);
    route.post("/dashboard/medical-records/{record_id}/update", medical_records::update);
    route.post(
        "/dashboard/medical-records/{record_id}/delete",
        medical_records::destroy,
    );
    route.get(
        "/dashboard/medical-directory/{medic_id}/history",
        medical_directory::history,
    );
    route.get(
        "/dashboard/medical-records/{record_id}/documents/{kind}/{index}",
        medical_directory::document,
    );
    route.get("/dashboard/medical-records/{record_id}", medical_directory::record);

    route
        .fallback(public_recruitment::directory_or_not_found)
        .without_middleware::<PreventRequestForgery>();
}
