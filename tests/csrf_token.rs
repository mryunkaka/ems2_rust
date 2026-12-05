use laravel::testing::prelude::*;

#[laravel::test]
async fn csrf_endpoint_returns_the_session_token_without_a_template_wrapper(app: Application) {
    let response = app.get("/auth/csrf-token").await;
    response.assert_ok();

    let token = response.text();
    assert_eq!(token.len(), 40);
    assert!(token.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    assert!(!token.contains('<'));
    assert!(!token.contains("csrf_token()"));
}
