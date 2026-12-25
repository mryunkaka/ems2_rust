use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::UserRh;

pub async fn relocation_notice() -> laravel::Result<Page> {
    Ok(inertia::render("PortalRelocation", props! {}))
}

pub async fn show(auth: Auth<UserRh>) -> laravel::Result<Redirect> {
    if auth.user().await?.is_some() {
        Ok(Redirect::to("/dashboard"))
    } else {
        Ok(Redirect::to("/login"))
    }
}
