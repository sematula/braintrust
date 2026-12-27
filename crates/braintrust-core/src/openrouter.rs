use crate::swarm::RosterMember;

/// Map a roster or bare model id to an OpenRouter `provider/model` slug.
///
/// Already-qualified slugs (those containing `/`) are returned unchanged unless
/// an explicit `openrouter_model` override is provided.
pub fn openrouter_model_slug(
    model: &str,
    provider: Option<&str>,
    explicit: Option<&str>,
) -> String {
    if let Some(slug) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return slug.to_string();
    }
    let model = model.trim();
    if model.contains('/') {
        return model.to_string();
    }
    let prefix = provider
        .and_then(openrouter_prefix_for_provider)
        .or_else(|| infer_openrouter_prefix(model));
    match prefix {
        Some(prefix) => format!("{prefix}/{model}"),
        None => model.to_string(),
    }
}

/// Resolve the OpenRouter slug for a model, consulting the roster when present.
pub fn resolve_openrouter_model(model: &str, roster: &[RosterMember]) -> String {
    let member = roster.iter().find(|m| {
        m.model == model || m.id == model || m.openrouter_model.as_deref() == Some(model)
    });
    openrouter_model_slug(
        model,
        member.map(|m| m.provider.as_str()),
        member.and_then(|m| m.openrouter_model.as_deref()),
    )
}

pub(crate) fn openrouter_prefix_for_provider(provider: &str) -> Option<&'static str> {
    match provider.trim().to_ascii_lowercase().as_str() {
        "openai" => Some("openai"),
        "xai" | "grok" => Some("x-ai"),
        "anthropic" | "claude" => Some("anthropic"),
        "google" | "gemini" => Some("google"),
        "meta" | "llama" => Some("meta-llama"),
        "mistral" => Some("mistralai"),
        "deepseek" => Some("deepseek"),
        "openrouter" => None,
        _ => None,
    }
}

fn infer_openrouter_prefix(model: &str) -> Option<&'static str> {
    let m = model.to_ascii_lowercase();
    if m.contains("claude") {
        Some("anthropic")
    } else if m.contains("grok") {
        Some("x-ai")
    } else if m.contains("gpt") || m.starts_with("o1") || m.starts_with("o3") || m.starts_with("o4")
    {
        Some("openai")
    } else if m.contains("gemini") {
        Some("google")
    } else if m.contains("llama") {
        Some("meta-llama")
    } else if m.contains("mistral") || m.contains("mixtral") {
        Some("mistralai")
    } else if m.contains("deepseek") {
        Some("deepseek")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::default_roster;

    #[test]
    fn maps_bare_roster_ids_to_openrouter_slugs() {
        assert_eq!(
            openrouter_model_slug("grok-4", Some("xai"), None),
            "x-ai/grok-4"
        );
        assert_eq!(
            openrouter_model_slug("gpt-4.1", Some("openai"), None),
            "openai/gpt-4.1"
        );
        assert_eq!(
            openrouter_model_slug("claude-sonnet-4", Some("anthropic"), None),
            "anthropic/claude-sonnet-4"
        );
    }

    #[test]
    fn keeps_existing_slugs_and_honors_explicit_override() {
        assert_eq!(
            openrouter_model_slug("openai/gpt-4.1", Some("openai"), None),
            "openai/gpt-4.1"
        );
        assert_eq!(
            openrouter_model_slug("custom-local", Some("custom"), Some("acme/custom-local")),
            "acme/custom-local"
        );
    }

    #[test]
    fn infers_prefix_from_bare_model_name() {
        assert_eq!(openrouter_model_slug("grok-4", None, None), "x-ai/grok-4");
        assert_eq!(
            openrouter_model_slug("gpt-4.1", None, None),
            "openai/gpt-4.1"
        );
        assert_eq!(
            openrouter_model_slug("claude-sonnet-4", None, None),
            "anthropic/claude-sonnet-4"
        );
    }

    #[test]
    fn resolve_uses_builtin_roster_defaults() {
        let roster = default_roster();
        assert_eq!(resolve_openrouter_model("grok-4", &roster), "x-ai/grok-4");
        assert_eq!(
            resolve_openrouter_model("gpt-4.1", &roster),
            "openai/gpt-4.1"
        );
        assert_eq!(
            resolve_openrouter_model("claude-sonnet-4", &roster),
            "anthropic/claude-sonnet-4"
        );
    }
}
