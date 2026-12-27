use braintrust_core::{
    CreateConversationRequest, MessageRole, RenameConversationRequest, SendMessageRequest,
    SendMessageResponse,
};
use loco_rs::prelude::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::models::store;
use crate::runtime::RunHub;
use crate::workers::swarm::{execute_swarm, SwarmJob};

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

#[debug_handler]
async fn list(State(ctx): State<AppContext>, Query(query): Query<SearchQuery>) -> Result<Response> {
    format::json(store::list_conversations(&ctx.db, query.q.as_deref()).await?)
}

#[debug_handler]
async fn create(
    State(ctx): State<AppContext>,
    Json(params): Json<CreateConversationRequest>,
) -> Result<Response> {
    format::json(store::create_conversation(&ctx.db, params.title).await?)
}

#[debug_handler]
async fn show(Path(id): Path<Uuid>, State(ctx): State<AppContext>) -> Result<Response> {
    format::json(store::get_conversation(&ctx.db, id).await?)
}

#[debug_handler]
async fn rename(
    Path(id): Path<Uuid>,
    State(ctx): State<AppContext>,
    Json(params): Json<RenameConversationRequest>,
) -> Result<Response> {
    format::json(store::rename_conversation(&ctx.db, id, params.title).await?)
}

#[debug_handler]
async fn destroy(Path(id): Path<Uuid>, State(ctx): State<AppContext>) -> Result<Response> {
    store::delete_conversation(&ctx.db, id).await?;
    format::json(serde_json::json!({ "ok": true }))
}

#[debug_handler]
async fn messages(Path(id): Path<Uuid>, State(ctx): State<AppContext>) -> Result<Response> {
    format::json(store::list_messages(&ctx.db, id).await?)
}

#[debug_handler]
async fn send_message(
    Path(id): Path<Uuid>,
    State(ctx): State<AppContext>,
    Json(params): Json<SendMessageRequest>,
) -> Result<Response> {
    store::get_conversation(&ctx.db, id).await?;
    let user_row =
        store::insert_message(&ctx.db, id, MessageRole::User, params.content.clone()).await?;
    let run_id = Uuid::new_v4();
    if let Some(hub) = ctx.shared_store.get::<RunHub>() {
        let _ = hub.start(run_id);
    }
    let job = SwarmJob {
        run_id,
        conversation_id: id,
        prompt: params.content,
        target: params.target,
    };
    let ctx_clone = ctx.clone();
    tokio::spawn(async move {
        if let Err(err) = execute_swarm(&ctx_clone, job).await {
            tracing::error!(error = %err, "swarm run failed");
        }
    });
    let messages = store::list_messages(&ctx.db, id).await?;
    let user_message = messages
        .into_iter()
        .find(|m| m.id == user_row.id)
        .ok_or_else(|| Error::NotFound)?;
    format::json(SendMessageResponse {
        user_message,
        run_id,
    })
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/conversations")
        .add("/", get(list))
        .add("/", post(create))
        .add("/{id}", get(show))
        .add("/{id}", patch(rename))
        .add("/{id}", delete(destroy))
        .add("/{id}/messages", get(messages))
        .add("/{id}/messages", post(send_message))
}
