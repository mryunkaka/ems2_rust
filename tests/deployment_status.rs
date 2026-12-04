use laravel::testing::prelude::*;

#[laravel::test]
async fn deployment_status_reports_only_branch_and_valid_commit_without_caching(app: Application) {
    let response = app.get("/ajax/deployment_status.php").await;
    response.assert_ok();
    assert_eq!(
        response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate, max-age=0")
    );
    assert_eq!(response.header("pragma"), Some("no-cache"));
    let body = response.json();
    assert_eq!(body["ok"], true);
    assert!(body["branch"].is_string());
    let commit = body["commit"].as_str().expect("commit is a string");
    assert!((40..=64).contains(&commit.len()));
    assert!(commit.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let serialized = body.to_string();
    assert!(!serialized.contains("/mnt/data"));
    assert!(!serialized.contains(".git"));
}
