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
    /// Exact OpenRouter `provider/model` slug used when a call falls back to OpenRouter.
    #[serde(default)]
    pub openrouter_model: Option<String>,
    pub enabled: bool,
}

/// Chat send target: the Braintrust swarm, or one enrolled roster model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatTarget {
    #[default]
    Braintrust,
    Model {
        model: String,
    },
}

impl ChatTarget {
    pub fn is_braintrust(&self) -> bool {
        matches!(self, Self::Braintrust)
    }

    pub fn model_id(&self) -> Option<&str> {
        match self {
            Self::Braintrust => None,
            Self::Model { model } => Some(model.as_str()),
        }
    }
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
    /// Planning model recorded for this run. Kept as `orchestrator_model` for stored traces.
    pub orchestrator_model: String,
    #[serde(default)]
    pub planning_model: String,
    #[serde(default)]
    pub synthesis_model: String,
    /// When set, this reply came from a single enrolled model rather than the swarm.
    #[serde(default)]
    pub single_model: Option<String>,
    pub steps: Vec<SwarmStep>,
    pub created_at: DateTime<Utc>,
    pub total_latency_ms: Option<i64>,
}

impl SwarmTrace {
    pub fn is_single_model(&self) -> bool {
        self.single_model
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmResult {
    pub answer: String,
    pub trace: SwarmTrace,
}
