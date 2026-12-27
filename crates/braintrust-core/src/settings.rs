use serde::{Deserialize, Serialize};

use crate::swarm::{RosterMember, SwarmMode};

pub const DEFAULT_ORCHESTRATOR_MODEL: &str = DEFAULT_PLANNING_MODEL;
pub const DEFAULT_PLANNING_MODEL: &str = "openai/gpt-4.1-mini";
pub const DEFAULT_SYNTHESIS_MODEL: &str = "anthropic/claude-sonnet-4";
pub const DEFAULT_XAI_CLIENT_ID: &str = "b1a00492-073a-47ea-816f-4c329264a828";

/// Fast, reliable OpenRouter models recommended for initial planning / routing.
pub const RECOMMENDED_PLANNING_MODELS: &[(&str, &str)] = &[
    ("openai/gpt-4.1-mini", "GPT-4.1 mini · fast planning"),
    (
        "google/gemini-2.5-flash",
        "Gemini 2.5 Flash · fast planning",
    ),
    (
        "anthropic/claude-3.5-haiku",
        "Claude 3.5 Haiku · fast planning",
    ),
    ("openrouter/auto", "OpenRouter Auto · routed planning"),
];

/// High-capability OpenRouter models recommended for final synthesis / judging.
pub const RECOMMENDED_SYNTHESIS_MODELS: &[(&str, &str)] = &[
    (
        "anthropic/claude-sonnet-4",
        "Claude Sonnet 4 · frontier synthesis",
    ),
    ("openai/gpt-4.1", "GPT-4.1 · frontier synthesis"),
    ("x-ai/grok-4", "Grok 4 · frontier synthesis"),
    (
        "google/gemini-2.5-pro",
        "Gemini 2.5 Pro · frontier synthesis",
    ),
];

#[derive(Debug, Clone, Serialize)]
pub struct AppSettings {
    /// Planning model used for initial routing and `OrchestratorPlan` generation.
    pub planning_model: String,
    /// Synthesis / summary model used for Collaborate refine and Compete judge.
    pub synthesis_model: String,
    /// Back-compat alias of [`Self::planning_model`].
    pub orchestrator_model: String,
    pub default_mode: SwarmMode,
    pub roster: Vec<RosterMember>,
    pub xai_client_id: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            planning_model: DEFAULT_PLANNING_MODEL.to_string(),
            synthesis_model: DEFAULT_SYNTHESIS_MODEL.to_string(),
            orchestrator_model: DEFAULT_PLANNING_MODEL.to_string(),
            default_mode: SwarmMode::Auto,
            roster: default_roster(),
            xai_client_id: DEFAULT_XAI_CLIENT_ID.to_string(),
        }
    }
}

impl AppSettings {
    pub fn normalize(mut self) -> Self {
        if self.planning_model.trim().is_empty() {
            self.planning_model = if self.orchestrator_model.trim().is_empty() {
                DEFAULT_PLANNING_MODEL.to_string()
            } else {
                self.orchestrator_model.clone()
            };
        }
        if self.synthesis_model.trim().is_empty() {
            self.synthesis_model = DEFAULT_SYNTHESIS_MODEL.to_string();
        }
        self.orchestrator_model = self.planning_model.clone();
        for member in &mut self.roster {
            if member
                .openrouter_model
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            {
                member.openrouter_model = Some(crate::openrouter::openrouter_model_slug(
                    &member.model,
                    Some(&member.provider),
                    None,
                ));
            }
        }
        self
    }
}

#[derive(Debug, Deserialize)]
struct AppSettingsWire {
    #[serde(default)]
    planning_model: Option<String>,
    #[serde(default)]
    synthesis_model: Option<String>,
    #[serde(default)]
    orchestrator_model: Option<String>,
    #[serde(default)]
    default_mode: SwarmMode,
    #[serde(default = "default_roster")]
    roster: Vec<RosterMember>,
    #[serde(default = "default_xai_client_id")]
    xai_client_id: String,
}

fn default_xai_client_id() -> String {
    DEFAULT_XAI_CLIENT_ID.to_string()
}

impl<'de> Deserialize<'de> for AppSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = AppSettingsWire::deserialize(deserializer)?;
        let planning = wire
            .planning_model
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                wire.orchestrator_model
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| DEFAULT_PLANNING_MODEL.to_string());
        let synthesis = wire
            .synthesis_model
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SYNTHESIS_MODEL.to_string());
        Ok(Self {
            orchestrator_model: planning.clone(),
            planning_model: planning,
            synthesis_model: synthesis,
            default_mode: wire.default_mode,
            roster: wire.roster,
            xai_client_id: wire.xai_client_id,
        }
        .normalize())
    }
}

pub fn default_roster() -> Vec<RosterMember> {
    vec![
        RosterMember {
            id: "grok".into(),
            display_name: "Grok".into(),
            provider: "xai".into(),
            model: "grok-4".into(),
            openrouter_model: Some("x-ai/grok-4".into()),
            enabled: true,
        },
        RosterMember {
            id: "openai".into(),
            display_name: "OpenAI".into(),
            provider: "openai".into(),
            model: "gpt-4.1".into(),
            openrouter_model: Some("openai/gpt-4.1".into()),
            enabled: true,
        },
        RosterMember {
            id: "claude".into(),
            display_name: "Claude".into(),
            provider: "anthropic".into(),
            model: "claude-sonnet-4".into(),
            openrouter_model: Some("anthropic/claude-sonnet-4".into()),
            enabled: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_legacy_settings_json_with_orchestrator_model() {
        let raw = r#"{
            "orchestrator_model": "openrouter/auto",
            "default_mode": "auto",
            "roster": [
                {"id":"grok","display_name":"Grok","provider":"xai","model":"grok-4","enabled":true}
            ],
            "xai_client_id": "legacy-client"
        }"#;
        let settings: AppSettings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.planning_model, "openrouter/auto");
        assert_eq!(settings.orchestrator_model, "openrouter/auto");
        assert_eq!(settings.synthesis_model, DEFAULT_SYNTHESIS_MODEL);
        assert_eq!(
            settings.roster[0].openrouter_model.as_deref(),
            Some("x-ai/grok-4")
        );
        assert_eq!(settings.xai_client_id, "legacy-client");
    }

    #[test]
    fn loads_new_planning_and_synthesis_fields() {
        let raw = r#"{
            "planning_model": "google/gemini-2.5-flash",
            "synthesis_model": "openai/gpt-4.1",
            "default_mode": "compete",
            "roster": [],
            "xai_client_id": "abc"
        }"#;
        let settings: AppSettings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.planning_model, "google/gemini-2.5-flash");
        assert_eq!(settings.synthesis_model, "openai/gpt-4.1");
        assert_eq!(settings.default_mode, SwarmMode::Compete);
    }
}
