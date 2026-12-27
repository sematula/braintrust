use serde::{Deserialize, Serialize};

use crate::swarm::{RosterMember, SwarmMode};

pub const DEFAULT_ORCHESTRATOR_MODEL: &str = "openrouter/auto";
pub const DEFAULT_XAI_CLIENT_ID: &str = "b1a00492-073a-47ea-816f-4c329264a828";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub orchestrator_model: String,
    pub default_mode: SwarmMode,
    pub roster: Vec<RosterMember>,
    pub xai_client_id: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            orchestrator_model: DEFAULT_ORCHESTRATOR_MODEL.to_string(),
            default_mode: SwarmMode::Auto,
            roster: default_roster(),
            xai_client_id: DEFAULT_XAI_CLIENT_ID.to_string(),
        }
    }
}

pub fn default_roster() -> Vec<RosterMember> {
    vec![
        RosterMember {
            id: "grok".into(),
            display_name: "Grok".into(),
            provider: "xai".into(),
            model: "grok-4".into(),
            enabled: true,
        },
        RosterMember {
            id: "openai".into(),
            display_name: "OpenAI".into(),
            provider: "openai".into(),
            model: "gpt-4.1".into(),
            enabled: true,
        },
        RosterMember {
            id: "claude".into(),
            display_name: "Claude".into(),
            provider: "anthropic".into(),
            model: "claude-sonnet-4".into(),
            enabled: true,
        },
    ]
}
