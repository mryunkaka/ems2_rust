use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{
    account_pin, auth, frontend, leave_requests, medical_center_pulls, pharmacy_quiz, pharmacy_sales,
    profile_documents, registration,
};

pub fn routes(route: &mut Router) {
    // Keep the app on clean Rust routes. The Dioxus bundle is still served from
    // /dioxus/assets, while direct entry and refresh resolve through /login or
    // the corresponding registered page handler.
    route.redirect("/", "/login");
    route.redirect("/dioxus", "/login");
    route.redirect("/dioxus/dioxus", "/login");
    // Clean Rust/Dioxus page URLs are primary; legacy .php paths below remain
    // as compatibility aliases for bookmarks and integrations.
    // Register the framework's canonical auth page at the clean Rust route so
    // protected pages never send users through a legacy .php URL.
    route.get("/login", auth::show_login);
    route.get("/register", frontend::registration);
    route.post("/login/process", auth::login);
    route.post("/register/process", registration::store);
    route.get("/logout", auth::logout);
    route.post("/logout", auth::logout);
    route.get("/dashboard", frontend::dashboard);
    route.get("/pharmacy/recap", frontend::pharmacy_recap);
    route.get("/medical-center/monitor", frontend::medical_center_monitor);
    route.get("/hr/leave-requests", leave_requests::page);
    route.get("/hr/leave-tracking", leave_requests::page);
    route.get("/hr/leave-history", leave_requests::page);
    route.get("/account/documents", profile_documents::page);
    route.post("/account/pin", account_pin::change);
    route.get("/dashboard/pengajuan_cuti_resign.php", leave_requests::page);
    route.get("/dashboard/tracking_cuti_resign.php", leave_requests::page);
    route.get("/dashboard/history_cuti_resign.php", leave_requests::page);
    route.get("/api/ui/leave-requests", leave_requests::index);
    route.get("/api/ui/leave-request-detail", leave_requests::detail);
    route.get("/dashboard/pengajuan_cuti_resign_action.php", leave_requests::detail);
    route.get("/api/ui/leave-tracking", leave_requests::tracking);
    route.get("/api/ui/leave-history", leave_requests::history);
    route.get("/api/ui/profile-documents", profile_documents::index);
    route.get("/actions/profile-documents", profile_documents::show);
    route.post("/actions/leave-requests", leave_requests::process);
    route.post("/actions/pengajuan_cuti_resign_action.php", leave_requests::process);
    route.post("/dashboard/pengajuan_cuti_resign_action.php", leave_requests::process);
    route.post("/actions/leave-tracking", leave_requests::process);
    route.post("/dashboard/tracking_cuti_resign_action.php", leave_requests::process);
    route.get("/auth/login.php", auth::redirect_legacy_login);
    route.get("/auth/register.php", frontend::registration);
    route.get("/auth/csrf-token", frontend::csrf_token);
    route.get("/auth/check_session.php", auth::check_session);
    route.get("/actions/get_farmasi_deadline.php", frontend::farmasi_deadline);
    route.get("/actions/get_farmasi_status.php", frontend::farmasi_status);
    route.get("/actions/check_farmasi_notif.php", frontend::farmasi_notification);
    route.get("/actions/get_fairness_status.php", frontend::farmasi_fairness);
    route.get("/actions/get_farmasi_settings.php", frontend::farmasi_settings);
    route.get("/actions/get_global_cooldown.php", frontend::global_cooldown);
    route.get("/actions/get_online_medics.php", frontend::online_medics);
    route.get("/actions/export_rekap_farmasi.php", frontend::export_pharmacy_recap);
    route.get("/actions/check_farmasi_duty_limits.php", frontend::farmasi_duty_limits);
    route
        .post("/actions/ping_farmasi_activity.php", frontend::ping_farmasi_activity)
        .without_middleware::<PreventRequestForgery>();
    route.post("/actions/toggle_farmasi_status.php", frontend::toggle_farmasi_status);
    route.post("/actions/force_offline_medis.php", frontend::force_offline_medic);
    route.post("/actions/save_farmasi_settings.php", frontend::save_farmasi_settings);
    route.post("/actions/confirm_farmasi_online.php", frontend::confirm_farmasi_online);
    route.post("/actions/set_farmasi_offline.php", frontend::set_farmasi_offline);
    route.post("/actions/auto_offline_farmasi.php", frontend::auto_offline_farmasi);
    route.post("/actions/delete_pharmacy_sales.php", pharmacy_sales::destroy);
    route.post("/actions/store_pharmacy_sale.php", pharmacy_sales::store);
    route.get("/actions/get_farmasi_quiz_state.php", pharmacy_quiz::state);
    route.post("/actions/submit_farmasi_quiz_answer.php", pharmacy_quiz::submit);
    route.post("/actions/finish_farmasi_quiz_session.php", pharmacy_quiz::finish);
    route.post("/auth/login_process.php", auth::login);
    route.post("/auth/register_process.php", registration::store);
    route.get("/api/ui/dashboard", frontend::dashboard_data);
    route.get("/api/ui/pharmacy-sales", frontend::pharmacy_sales);
    route.get("/api/ui/pharmacy-sales-form", pharmacy_sales::create_form);
    route.get("/api/ui/medical-center-monitor", frontend::medical_center_monitor_data);
    route.get("/dashboard/index.php", frontend::dashboard);
    route.get("/dashboard/rekap_farmasi.php", frontend::pharmacy_recap);
    route.get(
        "/dashboard/medical_center_records_monitor.php",
        frontend::medical_center_monitor,
    );
    route.post(
        "/dashboard/medical_center_records_monitor.php",
        medical_center_pulls::store,
    );
    route.get("/auth/logout.php", auth::logout);
    route.post("/auth/logout.php", auth::logout);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
