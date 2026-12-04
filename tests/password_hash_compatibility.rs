use laravel::testing::prelude::*;

const PHP_BCRYPT_FIXTURE: &str = "$2y$04$a9HGSbUlt6ROC/0RbtifQeHAmi7EW/Rw79QzUFHdgVa87HZpollem";

#[laravel::test]
async fn verifies_php_style_bcrypt_hashes_without_changing_them(_app: Application) {
    assert!(laravel::hash::check("emS2-fixture-only-PIN", PHP_BCRYPT_FIXTURE).await);
    assert!(!laravel::hash::check("incorrect synthetic PIN", PHP_BCRYPT_FIXTURE).await);
}
