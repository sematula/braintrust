use std::convert::Infallible;
use std::time::Duration;

use axum::response::sse::{Event, KeepAlive, Sse};
use futures::StreamExt as FuturesStreamExt;
use loco_rs::prelude::*;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt as TokioStreamExt;
use uuid::Uuid;

use crate::runtime::RunHub;

#[debug_handler]
async fn events(
    Path(id): Path<Uuid>,
    State(ctx): State<AppContext>,
) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>> {
    let hub = ctx
        .shared_store
        .get::<RunHub>()
        .ok_or_else(|| Error::Message("run hub missing".into()))?;
    let history = hub.history(id);
    let rx = hub
        .subscribe(id)
        .or_else(|| Some(hub.start(id)))
        .ok_or_else(|| Error::NotFound)?;
    let replay = futures::stream::iter(
        history
            .into_iter()
            .map(|payload| Ok(Event::default().data(payload))),
    );
    let live = TokioStreamExt::filter_map(BroadcastStream::new(rx), |msg| match msg {
        Ok(payload) => Some(Ok(Event::default().data(payload))),
        Err(_) => None,
    });
    Ok(Sse::new(FuturesStreamExt::chain(replay, live))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(10))))
}

#[debug_handler]
async fn stop(Path(id): Path<Uuid>, State(ctx): State<AppContext>) -> Result<Response> {
    if let Some(hub) = ctx.shared_store.get::<RunHub>() {
        hub.cancel(id);
    }
    format::json(serde_json::json!({ "ok": true }))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/runs")
        .add("/{id}/events", get(events))
        .add("/{id}/stop", post(stop))
}
