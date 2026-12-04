use laravel::Application;
use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;

use crate::http::middleware::example_middleware;
use crate::models::EmsUsers;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|services| {
            services.instance(EmsUsers);
        })
        .with_auth(|auth, _| {
            auth.session::<EmsUsers>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            // The app is bound to loopback behind Cloudflared or the host's local reverse proxy.
            // Trust forwarded scheme/host headers only from those local proxy addresses.
            middleware.trust_proxies(["127.0.0.1", "::1"]);
            middleware.replace(EncryptCookies::except(["remember_login"]));
            middleware.web(|web| {
                web.append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
