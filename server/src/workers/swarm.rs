use async_trait::async_trait;
use braintrust_core::{ChatTarget, ChatTurn, MessageRole, StreamEvent, SwarmEngine};
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::crypto::CredentialCipher;
use crate::models::store;
use crate::providers::RoutedClient;
use crate::runtime::RunHub;

pub struct SwarmWorker {
    pub ctx: AppContext,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SwarmJob {
    pub run_id: Uuid,
    pub conversation_id: Uuid,
    pub prompt: String,
    #[serde(default)]
    pub target: ChatTarget,
}

#[async_trait]
impl BackgroundWorker<SwarmJob> for SwarmWorker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    async fn perform(&self, args: SwarmJob) -> Result<()> {
        execute_swarm(&self.ctx, args).await
    }
}

pub async fn execute_swarm(ctx: &AppContext, args: SwarmJob) -> Result<()> {
    let cipher = ctx
        .shared_store
        .get::<CredentialCipher>()
        .ok_or_else(|| Error::Message("cipher missing".into()))?;
    let hub = ctx
        .shared_store
        .get::<RunHub>()
        .ok_or_else(|| Error::Message("run hub missing".into()))?;

    let settings = store::load_settings(&ctx.db).await?;
    let history_rows = store::list_messages(&ctx.db, args.conversation_id).await?;
    let history: Vec<ChatTurn> = history_rows
        .iter()
        .filter(|m| m.role != MessageRole::System)
        .map(|m| ChatTurn {
            role: match m.role {
                MessageRole::Assistant => "assistant".into(),
                _ => "user".into(),
            },
            content: m.content.clone(),
        })
        .collect();

    let client = RoutedClient::new(ctx.db.clone(), cipher.clone());
    let engine = SwarmEngine::new(client);
    let hub_for_sink = hub.clone();
    let sink = std::sync::Arc::new(move |event: StreamEvent| hub_for_sink.emit(event));
    let run_id = args.run_id;
    let hub_cancel = hub.clone();

    match engine
        .run_with_target(
            run_id,
            &settings,
            &history,
            &args.prompt,
            &args.target,
            sink,
            move || hub_cancel.is_cancelled(run_id),
        )
        .await
    {
        Ok(result) => {
            let assistant = store::insert_message(
                &ctx.db,
                args.conversation_id,
                MessageRole::Assistant,
                result.answer.clone(),
            )
            .await?;
            let mut trace = result.trace;
            trace.message_id = Some(assistant.id);
            store::persist_trace(&ctx.db, assistant.id, &trace).await?;
            hub.emit(StreamEvent::Done {
                run_id,
                message_id: assistant.id,
                answer: result.answer,
                trace,
            });
        }
        Err(err) => {
            hub.emit(StreamEvent::Error {
                run_id,
                message: err.to_string(),
            });
        }
    }
    Ok(())
}
