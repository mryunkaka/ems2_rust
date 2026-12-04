use laravel::testing::prelude::*;

#[laravel::test]
async fn the_root_url_redirects_to_the_ems2_login_page(app: Application) {
    app.get("/").await.assert_redirect_to("/auth/login.php");
}

#[laravel::test]
async fn the_ems2_login_page_renders(app: Application) {
    app.get("/auth/login.php?unit=alta").await.assert_ok();
}
