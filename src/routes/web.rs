use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::auth;

pub fn routes(route: &mut Router) {
    route.redirect("/", "/auth/login.php");
    route.get("/auth/login.php", auth::show_login);
    route.post("/auth/login_process.php", auth::login);
    route.get("/dashboard/index.php", auth::dashboard);
    route.post("/auth/logout.php", auth::logout);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
