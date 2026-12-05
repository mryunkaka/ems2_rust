use laravel::http::middleware::PreventRequestForgery;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{
    account_pin, account_profile, activity_feed, ai_queue_status, ai_queue_submit, ai_queue_work, ai_usage_monitoring,
    attendance_report, auth, birthday_notices, consumer_import, consumer_name_corrections, consumer_sales,
    cooperation_member_status, deployment_status, document_search, forensic_access, forensic_archive,
    forensic_private_patients, forensic_visum, frontend, heartbeat, inbox, leave_requests, medical_center_pulls,
    medical_record_delete, medical_record_edit, medical_records, medical_service_preview, pharmacy_manual_sales,
    pharmacy_quiz, pharmacy_sales, private_medical_search, profile_documents, push_subscriptions, registration, salary,
    search_dpjp, search_medic, search_user_rh, secure_files, surat_code, training_availability,
};

pub fn routes(route: &mut Router) {
    // Keep the app on clean Rust routes. The Dioxus bundle is still served from
    // /dioxus/assets, while direct entry and refresh resolve through /login or
    // the corresponding registered page handler.
    route.redirect("/", "/login");
    // Compatibility for bookmarks that address the legacy PHP front controller.
    route.redirect("/index.php", "/dashboard/rekap_farmasi.php");
    // Historical entry URLs resolve to the clean Rust login route. Dioxus
    // assets remain under /dioxus/assets without exposing its mount path.
    route.redirect("/dioxus", "/login");
    route.redirect("/dioxus/dioxus", "/login");
    // Clean Rust/Dioxus page URLs are primary; legacy .php paths below remain
    // as compatibility aliases for bookmarks and integrations.
    // Register the framework's canonical auth page at the clean Rust route so
    // protected pages never send users through a legacy .php URL.
    route.get("/login", auth::show_login);
    route.get("/register", frontend::registration);
    route.get("/pindah.php", frontend::migration_notice);
    route.get("/public/pindah.php", frontend::migration_notice);
    route.post("/login/process", auth::login);
    route.post("/register/process", registration::store);
    route.get("/logout", auth::logout);
    route.post("/logout", auth::logout);
    route
        .get("/dashboard", frontend::dashboard)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/forensic/access", frontend::forensic_access_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/forensic_private_access_manage.php",
            frontend::forensic_access_page,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/forensic/private-patients", frontend::forensic_private_patients_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/forensic_private_patients.php",
            frontend::forensic_private_patients_page,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/forensic/visum", frontend::forensic_visum_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/forensic_visum_results.php", frontend::forensic_visum_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/forensic/archive", frontend::forensic_archive_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/forensic_archive.php", frontend::forensic_archive_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/inbox", frontend::inbox_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/hr/user-availability", frontend::user_availability_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/ai/queue-monitor", frontend::ai_usage_queue_monitor_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/ai_usage_monitoring.php",
            frontend::ai_usage_queue_monitor_page,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/user_availability.php", frontend::user_availability_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/user-availability", training_availability::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.get(
        "/ajax/search_available_managers.php",
        training_availability::search_available_managers,
    );
    route
        .post("/api/ui/user-availability", training_availability::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/toggle_user_availability.php", training_availability::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/ai_queue_wait.php", frontend::ai_queue_wait_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/pharmacy/recap", frontend::pharmacy_recap)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/consumers", frontend::consumer_sales_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-center/attendance", attendance_report::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-center/attendance.xlsx", attendance_report::export)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/laporan_absensi.php", attendance_report::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/laporan_absensi_export.php", attendance_report::export)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/attendance-report", attendance_report::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/activity-feed", activity_feed::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_activities.php", activity_feed::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-center/monitor", frontend::medical_center_monitor)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-services/preview", frontend::medical_service_preview_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-records", frontend::medical_service_preview_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-records/detail", frontend::medical_service_preview_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/medical-records/edit", frontend::medical_service_preview_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/rekam_medis_list.php",
            frontend::medical_service_preview_page,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/rekam_medis_view.php",
            frontend::medical_service_preview_page,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/rekam_medis_edit.php",
            frontend::medical_service_preview_page,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/ems_services.php", frontend::medical_service_preview_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/medical-services", medical_service_preview::summary)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/medical-records", medical_records::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/medical-records/{record_id}", medical_records::show)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/medical-records/{record_id}/edit", medical_record_edit::update)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post(
            "/api/ui/medical-records/{record_id}/delete",
            medical_record_delete::destroy,
        )
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post(
            "/dashboard/rekam_medis_edit_action.php",
            medical_record_edit::update_legacy,
        )
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/hr/leave-requests", leave_requests::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/hr/leave-tracking", leave_requests::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/hr/leave-history", leave_requests::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/account/documents", profile_documents::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/account/pin", account_pin::change)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/account/profile", account_profile::update)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/birthday_notices.php", birthday_notices::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_inbox.php", inbox::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/ajax/secure_file.php", secure_files::show)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/delete_inbox.php", inbox::delete)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/read_inbox.php", inbox::mark_read)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/save_push_subscription.php", push_subscriptions::store)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/pengajuan_cuti_resign.php", leave_requests::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/tracking_cuti_resign.php", leave_requests::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/history_cuti_resign.php", leave_requests::page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/leave-requests", leave_requests::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/leave-request-detail", leave_requests::detail)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/pengajuan_cuti_resign_action.php", leave_requests::detail)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/leave-tracking", leave_requests::tracking)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/leave-history", leave_requests::history)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/profile-documents", profile_documents::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/account-profile", account_profile::show)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/profile-documents", profile_documents::show)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/leave-requests", leave_requests::process)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/pengajuan_cuti_resign_action.php", leave_requests::process)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/pengajuan_cuti_resign_action.php", leave_requests::process)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/leave-tracking", leave_requests::process)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/tracking_cuti_resign_action.php", leave_requests::process)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.get("/auth/login.php", auth::redirect_legacy_login);
    route.get("/auth/register.php", frontend::registration);
    route.get("/auth/csrf-token", frontend::csrf_token);
    route.get("/auth/check_session.php", auth::check_session);
    route.get("/ajax/deployment_status.php", deployment_status::show);
    route.get("/ajax/ai_queue_status.php", ai_queue_status::show);
    route.get("/ajax/ai_usage_queue_status.php", ai_queue_status::monitor);
    route.get("/ajax/ai_usage_monitoring.php", ai_usage_monitoring::index);
    route
        .get("/ajax/generate_surat_code.php", surat_code::generate)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/ajax/generate_surat_code.php", surat_code::generate_post)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/ajax/search_dpjp.php", search_dpjp::search)
        .middleware(Throttle::per_minute(60).bucket("dpjp-search"));
    route
        .post("/ajax/ems_preview_price.php", medical_service_preview::preview)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/medical-services/price-preview", medical_service_preview::preview)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/medical-services", medical_service_preview::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/ems_services.php", medical_service_preview::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/medical-services/delete", medical_service_preview::destroy)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post(
            "/dashboard/rekap_delete_bulk.php",
            medical_service_preview::destroy_legacy,
        )
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.get("/actions/search_medic.php", search_medic::search);
    route.get("/ajax/search_user_rh.php", search_user_rh::search);
    route
        .get(
            "/ajax/search_private_medical_records.php",
            private_medical_search::search,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/forensic-private-access", forensic_access::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/forensic-private-access", forensic_access::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/forensic_private_access_action.php", forensic_access::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/forensic-private-patients", forensic_private_patients::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/api/ui/forensic-private-patients/{case_id}",
            forensic_private_patients::show,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/forensic-private-patients", forensic_private_patients::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/forensic-visum", forensic_visum::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/forensic-visum", forensic_visum::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/forensic-archives", forensic_archive::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/forensic-archives", forensic_archive::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.get("/ajax/document_search.php", document_search::search);
    route
        .get(
            "/ajax/get_cooperation_member_status.php",
            cooperation_member_status::show,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post(
            "/api/pharmacy/cooperation-member-status",
            cooperation_member_status::show_post,
        )
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/ajax/ai_queue_submit.php", ai_queue_submit::store)
        .middleware(PreventRequestForgery::new());
    route
        .post("/ajax/ai_queue_work.php", ai_queue_work::store)
        .middleware(PreventRequestForgery::new())
        .middleware(Throttle::per_minute(30).bucket("ai-queue-browser-worker"));
    route.get("/actions/heartbeat.php", heartbeat::show);
    route
        .get("/actions/get_farmasi_deadline.php", frontend::farmasi_deadline)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_farmasi_status.php", frontend::farmasi_status)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.get("/actions/check_farmasi_notif.php", frontend::farmasi_notification);
    route
        .get("/actions/get_fairness_status.php", frontend::farmasi_fairness)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_farmasi_settings.php", frontend::farmasi_settings)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_global_cooldown.php", frontend::global_cooldown)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_online_medics.php", frontend::online_medics)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/export_rekap_farmasi.php", frontend::export_pharmacy_recap)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/check_farmasi_duty_limits.php", frontend::farmasi_duty_limits)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/ping_farmasi_activity.php", frontend::ping_farmasi_activity)
        .without_middleware::<PreventRequestForgery>();
    route
        .post("/actions/toggle_farmasi_status.php", frontend::toggle_farmasi_status)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/force_offline_medis.php", frontend::force_offline_medic)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/save_farmasi_settings.php", frontend::save_farmasi_settings)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/confirm_farmasi_online.php", frontend::confirm_farmasi_online)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/set_farmasi_offline.php", frontend::set_farmasi_offline)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.post("/actions/auto_offline_farmasi.php", frontend::auto_offline_farmasi);
    route
        .post("/actions/delete_pharmacy_sales.php", pharmacy_sales::destroy)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/store_pharmacy_sale.php", pharmacy_sales::store)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/pharmacy/manual-sales", pharmacy_manual_sales::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/actions/get_farmasi_quiz_state.php", pharmacy_quiz::state)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/submit_farmasi_quiz_answer.php", pharmacy_quiz::submit)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/finish_farmasi_quiz_session.php", pharmacy_quiz::finish)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.post("/auth/login_process.php", auth::login);
    route.post("/auth/register_process.php", registration::store);
    route
        .get("/api/ui/dashboard", frontend::dashboard_data)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/salary", salary::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/salary/payment", salary::pay)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/api/ui/salary/generate", salary::generate_manual)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/gaji_pay_process.php", salary::pay)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/gaji_action.php", salary::pay_legacy)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/dashboard/gaji_generate_manual.php", salary::generate_manual_legacy)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/pharmacy-sales", frontend::pharmacy_sales)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/consumer-sales", consumer_sales::index)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/consumer-identity", consumer_sales::identity_detail)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/import_sales_excel.php", consumer_import::import_sales)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post("/actions/koreksi_nama_konsumen.php", consumer_name_corrections::store)
        .middleware(PreventRequestForgery::new())
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/actions/download_import_sales_template.php",
            consumer_import::download_template,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/pharmacy-sales-form", pharmacy_sales::create_form)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/api/ui/medical-center-monitor", frontend::medical_center_monitor_data)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/index.php", frontend::dashboard)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/rekap_farmasi.php", frontend::pharmacy_recap)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/gaji.php", frontend::salary_recap_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/salary/recap", frontend::salary_recap_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get("/dashboard/konsumen.php", frontend::consumer_sales_page)
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .get(
            "/dashboard/medical_center_records_monitor.php",
            frontend::medical_center_monitor,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route
        .post(
            "/dashboard/medical_center_records_monitor.php",
            medical_center_pulls::store,
        )
        .middleware(crate::http::middleware::redirect_unauthenticated);
    route.get("/auth/logout.php", auth::logout);
    route.post("/auth/logout.php", auth::logout);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
