use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use braintrust_core::StreamEvent;
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct RunHub {
    inner: Arc<Mutex<HashMap<Uuid, broadcast::Sender<String>>>>,
    cancelled: Arc<Mutex<HashMap<Uuid, bool>>>,
}

impl RunHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&self, run_id: Uuid) -> broadcast::Receiver<String> {
        let (tx, rx) = broadcast::channel(256);
        self.inner.lock().unwrap().insert(run_id, tx);
        self.cancelled.lock().unwrap().insert(run_id, false);
        rx
    }

    pub fn subscribe(&self, run_id: Uuid) -> Option<broadcast::Receiver<String>> {
        self.inner
            .lock()
            .unwrap()
            .get(&run_id)
            .map(|tx| tx.subscribe())
    }

    pub fn emit(&self, event: StreamEvent) {
        let run_id = match &event {
            StreamEvent::Status { run_id, .. }
            | StreamEvent::Token { run_id, .. }
            | StreamEvent::Trace { run_id, .. }
            | StreamEvent::Done { run_id, .. }
            | StreamEvent::Error { run_id, .. } => *run_id,
        };
        if let Ok(payload) = serde_json::to_string(&event) {
            if let Some(tx) = self.inner.lock().unwrap().get(&run_id) {
                let _ = tx.send(payload);
            }
        }
    }

    pub fn cancel(&self, run_id: Uuid) {
        self.cancelled.lock().unwrap().insert(run_id, true);
    }

    pub fn is_cancelled(&self, run_id: Uuid) -> bool {
        self.cancelled
            .lock()
            .unwrap()
            .get(&run_id)
            .copied()
            .unwrap_or(false)
    }
}
