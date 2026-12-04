use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{auth, frontend, medical_center_pulls, registration};

pub fn routes(route: &mut Router) {
    route.redirect("/", "/auth/login.php");
    route.get("/auth/login.php", auth::show_login);
    route.get("/auth/csrf-token", frontend::csrf_token);
    route.get("/auth/check_session.php", auth::check_session);
    route.post("/auth/login_process.php", auth::login);
    route.post("/auth/register_process.php", registration::store);
    route.get("/dashboard/index.php", auth::dashboard);
    route.get(
        "/dashboard/medical_center_records_monitor.php",
        auth::medical_center_monitor,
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
