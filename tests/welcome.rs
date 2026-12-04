use laravel::testing::prelude::*;

#[laravel::test]
async fn the_root_url_redirects_to_the_ems2_login_page(app: Application) {
    app.get("/").await.assert_redirect_to("/dioxus/");
}

#[laravel::test]
async fn the_ems2_login_page_renders(app: Application) {
    app.get("/auth/login.php?unit=alta")
        .await
        .assert_redirect_to("/login?unit=alta");
    app.get("/login?unit=alta").await.assert_ok();
    app.get("/register?unit=alta").await.assert_ok();
}

#[laravel::test]
async fn duplicate_dioxus_path_redirects_to_the_static_entrypoint(app: Application) {
    app.get("/dioxus/dioxus").await.assert_redirect_to("/dioxus/");
}
