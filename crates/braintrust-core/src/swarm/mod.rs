mod orchestrator;

pub use orchestrator::*;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SwarmMode {
    Direct,
    Collaborate,
    Compete,
    #[default]
    Auto,
}

impl SwarmMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Collaborate => "collaborate",
            Self::Compete => "compete",
            Self::Auto => "auto",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "direct" => Some(Self::Direct),
            "collaborate" | "collaboration" => Some(Self::Collaborate),
            "compete" | "competition" => Some(Self::Compete),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterMember {
    pub id: String,
    pub display_name: String,
    pub provider: String,
    pub model: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrchestratorPlan {
    pub mode: SwarmMode,
    pub reason: String,
    pub direct_model: Option<String>,
    pub participants: Vec<PlanParticipant>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanParticipant {
    pub model: String,
    pub role: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceStepKind {
    Plan,
    Draft,
    Critique,
    Refine,
    Candidate,
    Judge,
    Synthesize,
    Final,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwarmStep {
    pub id: Uuid,
    pub round: i32,
    pub kind: TraceStepKind,
    pub model: String,
    pub role: Option<String>,
    pub content: String,
    pub latency_ms: Option<i64>,
    pub prompt_tokens: Option<i32>,
    pub completion_tokens: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwarmTrace {
    pub id: Uuid,
    pub message_id: Option<Uuid>,
    pub mode: SwarmMode,
    pub plan: OrchestratorPlan,
    pub orchestrator_model: String,
    pub steps: Vec<SwarmStep>,
    pub created_at: DateTime<Utc>,
    pub total_latency_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmResult {
    pub answer: String,
    pub trace: SwarmTrace,
}
