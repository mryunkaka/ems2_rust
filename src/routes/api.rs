use crate::http::handlers::sales_sync;
use laravel::prelude::*;
use serde_json::json;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.get("/sync_sales.php", sales_sync::index);

    route.fallback(async || laravel::abort(404));
}
