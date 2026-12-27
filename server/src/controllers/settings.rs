use braintrust_core::AppSettings;
use loco_rs::prelude::*;

use crate::models::store;

#[debug_handler]
async fn show(State(ctx): State<AppContext>) -> Result<Response> {
    format::json(store::load_settings(&ctx.db).await?)
}

#[debug_handler]
async fn update(
    State(ctx): State<AppContext>,
    Json(params): Json<AppSettings>,
) -> Result<Response> {
    format::json(store::save_settings(&ctx.db, &params).await?)
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/settings")
        .add("/", get(show))
        .add("/", put(update))
}
