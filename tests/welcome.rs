use laravel::testing::prelude::*;

#[laravel::test]
async fn the_root_url_redirects_to_the_ems2_login_page(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_legacy_front_controller_redirects_to_the_pharmacy_dashboard(app: Application) {
    app.get("/index.php")
        .await
        .assert_redirect_to("/dashboard/rekap_farmasi.php");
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
async fn dioxus_entry_paths_redirect_to_the_clean_rust_login_route(app: Application) {
    app.get("/dioxus/dioxus").await.assert_redirect_to("/login");
    app.get("/dioxus").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn inbox_page_requires_an_authenticated_session(app: Application) {
    app.get("/inbox").await.assert_redirect_contains("/login");
}

#[laravel::test]
async fn guest_redirect_keeps_https_when_requested_through_a_trusted_local_proxy(app: Application) {
    app.get("/hr/leave-requests")
        .with_ip([127, 0, 0, 1])
        .header("x-forwarded-proto", "https")
        .header("x-forwarded-host", "ems2-preview.example.test")
        .await
        .assert_redirect_to("https://ems2-preview.example.test/login");
}
