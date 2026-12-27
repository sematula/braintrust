use loco_rs::prelude::*;

async fn health() -> Result<Response> {
    format::json(serde_json::json!({ "ok": true, "service": "braintrust" }))
}

pub fn routes() -> Routes {
    Routes::new().prefix("/api").add("/health", get(health))
}
