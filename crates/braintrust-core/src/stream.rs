use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::swarm::{SwarmMode, SwarmTrace};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    Status {
        run_id: Uuid,
        stage: String,
        detail: String,
        mode: Option<SwarmMode>,
    },
    Token {
        run_id: Uuid,
        delta: String,
    },
    Trace {
        run_id: Uuid,
        trace: SwarmTrace,
    },
    Done {
        run_id: Uuid,
        message_id: Uuid,
        answer: String,
        trace: SwarmTrace,
    },
    Error {
        run_id: Uuid,
        message: String,
    },
}
