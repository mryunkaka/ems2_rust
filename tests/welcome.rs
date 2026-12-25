use laravel::testing::prelude::*;

#[laravel::test]
async fn the_welcome_page_renders(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn legacy_relocation_notice_is_available_at_both_paths(app: Application) {
    for path in ["/pindah.php", "/public/pindah.php"] {
        app.get(path)
            .await
            .assert_ok()
            .assert_inertia()
            .component("PortalRelocation");
    }
}
