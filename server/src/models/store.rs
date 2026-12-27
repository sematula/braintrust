use braintrust_core::{
    default_roster, ApiKeyRecord, AppSettings, Conversation, ConversationSummary, Message,
    MessageRole, ProviderKind, RosterMember, SubscriptionProvider, SubscriptionRecord,
    SubscriptionStatus, SwarmMode, SwarmStep, SwarmTrace, TraceStepKind, DEFAULT_PLANNING_MODEL,
    DEFAULT_SYNTHESIS_MODEL, DEFAULT_XAI_CLIENT_ID,
};
use chrono::Utc;
use loco_rs::prelude::*;
use sea_orm::{ActiveValue::Set, QueryOrder};
use uuid::Uuid;

use crate::crypto::CredentialCipher;
use crate::models::_entities::{
    api_keys, app_settings, conversations, messages, oauth_pending, subscriptions, swarm_steps,
    swarm_traces, users,
};

pub const LOCAL_USER_ID: Uuid = Uuid::from_u128(1);

pub async fn ensure_local_owner(db: &DatabaseConnection) -> Result<users::Model> {
    if let Some(user) = users::Entity::find_by_id(LOCAL_USER_ID).one(db).await? {
        ensure_settings(db, user.id).await?;
        return Ok(user);
    }
    let now = Utc::now();
    let user = users::ActiveModel {
        id: Set(LOCAL_USER_ID),
        email: Set("owner@localhost".into()),
        name: Set("Owner".into()),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
    }
    .insert(db)
    .await?;
    ensure_settings(db, user.id).await?;
    Ok(user)
}

pub async fn ensure_settings(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> Result<app_settings::Model> {
    if let Some(row) = canonical_settings_row(db, user_id).await? {
        return Ok(row);
    }
    let defaults = AppSettings::default();
    let now = Utc::now();
    Ok(app_settings::ActiveModel {
        id: Set(Uuid::new_v4()),
        user_id: Set(user_id),
        orchestrator_model: Set(defaults.planning_model.clone()),
        planning_model: Set(defaults.planning_model),
        synthesis_model: Set(defaults.synthesis_model),
        default_mode: Set(defaults.default_mode.as_str().into()),
        roster_json: Set(serde_json::to_value(defaults.roster).unwrap_or_default()),
        xai_client_id: Set(DEFAULT_XAI_CLIENT_ID.into()),
        host_id: Set(format!("urn:uuid:{}", Uuid::new_v4())),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
    }
    .insert(db)
    .await?)
}

pub fn settings_from_row(row: &app_settings::Model) -> AppSettings {
    let planning = first_nonempty(&[
        row.planning_model.as_str(),
        row.orchestrator_model.as_str(),
        DEFAULT_PLANNING_MODEL,
    ]);
    let synthesis = first_nonempty(&[row.synthesis_model.as_str(), DEFAULT_SYNTHESIS_MODEL]);
    AppSettings {
        planning_model: planning.clone(),
        synthesis_model: synthesis,
        orchestrator_model: planning,
        default_mode: SwarmMode::parse(&row.default_mode).unwrap_or(SwarmMode::Auto),
        roster: serde_json::from_value(row.roster_json.clone())
            .unwrap_or_else(|_| default_roster()),
        xai_client_id: row.xai_client_id.clone(),
    }
    .normalize()
}

fn first_nonempty(values: &[&str]) -> String {
    values
        .iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

async fn canonical_settings_row(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> Result<Option<app_settings::Model>> {
    let mut rows = app_settings::Entity::find()
        .filter(app_settings::Column::UserId.eq(user_id))
        .order_by_desc(app_settings::Column::UpdatedAt)
        .all(db)
        .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let canonical = rows.remove(0);
    for extra in rows {
        app_settings::Entity::delete_by_id(extra.id)
            .exec(db)
            .await?;
    }
    Ok(Some(canonical))
}

pub async fn load_settings(db: &DatabaseConnection) -> Result<AppSettings> {
    let user = ensure_local_owner(db).await?;
    let row = ensure_settings(db, user.id).await?;
    Ok(settings_from_row(&row))
}

pub async fn save_settings(db: &DatabaseConnection, settings: &AppSettings) -> Result<AppSettings> {
    let user = ensure_local_owner(db).await?;
    let row = ensure_settings(db, user.id).await?;
    let mut active: app_settings::ActiveModel = row.into();
    let settings = settings.clone().normalize();
    active.orchestrator_model = Set(settings.planning_model.clone());
    active.planning_model = Set(settings.planning_model.clone());
    active.synthesis_model = Set(settings.synthesis_model.clone());
    active.default_mode = Set(settings.default_mode.as_str().into());
    active.roster_json = Set(serde_json::to_value(&settings.roster).unwrap_or_default());
    active.xai_client_id = Set(settings.xai_client_id.clone());
    active.updated_at = Set(Utc::now().into());
    let saved = active.update(db).await?;
    Ok(settings_from_row(&saved))
}

pub async fn list_conversations(
    db: &DatabaseConnection,
    query: Option<&str>,
) -> Result<Vec<ConversationSummary>> {
    let user = ensure_local_owner(db).await?;
    let mut finder = conversations::Entity::find()
        .filter(conversations::Column::UserId.eq(user.id))
        .order_by_desc(conversations::Column::UpdatedAt);
    if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
        finder = finder.filter(conversations::Column::Title.contains(q));
    }
    let rows = finder.all(db).await?;
    let mut out = Vec::new();
    for row in rows {
        let preview = messages::Entity::find()
            .filter(messages::Column::ConversationId.eq(row.id))
            .order_by_desc(messages::Column::CreatedAt)
            .one(db)
            .await?
            .map(|m| m.content.chars().take(80).collect());
        out.push(ConversationSummary {
            id: row.id,
            title: row.title,
            updated_at: row.updated_at.into(),
            preview,
        });
    }
    Ok(out)
}

pub async fn create_conversation(
    db: &DatabaseConnection,
    title: Option<String>,
) -> Result<Conversation> {
    let user = ensure_local_owner(db).await?;
    let now = Utc::now();
    let row = conversations::ActiveModel {
        id: Set(Uuid::new_v4()),
        user_id: Set(user.id),
        title: Set(title.unwrap_or_else(|| "New conversation".into())),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
    }
    .insert(db)
    .await?;
    Ok(conversation_from_row(row))
}

pub async fn get_conversation(db: &DatabaseConnection, id: Uuid) -> Result<Conversation> {
    let row = conversations::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| Error::NotFound)?;
    Ok(conversation_from_row(row))
}

pub async fn rename_conversation(
    db: &DatabaseConnection,
    id: Uuid,
    title: String,
) -> Result<Conversation> {
    let row = conversations::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| Error::NotFound)?;
    let mut active: conversations::ActiveModel = row.into();
    active.title = Set(title);
    active.updated_at = Set(Utc::now().into());
    Ok(conversation_from_row(active.update(db).await?))
}

pub async fn delete_conversation(db: &DatabaseConnection, id: Uuid) -> Result<()> {
    conversations::Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

pub async fn touch_conversation(db: &DatabaseConnection, id: Uuid) -> Result<()> {
    if let Some(row) = conversations::Entity::find_by_id(id).one(db).await? {
        let mut active: conversations::ActiveModel = row.into();
        active.updated_at = Set(Utc::now().into());
        active.update(db).await?;
    }
    Ok(())
}

pub async fn list_messages(db: &DatabaseConnection, conversation_id: Uuid) -> Result<Vec<Message>> {
    let rows = messages::Entity::find()
        .filter(messages::Column::ConversationId.eq(conversation_id))
        .order_by_asc(messages::Column::CreatedAt)
        .all(db)
        .await?;
    let mut out = Vec::new();
    for row in rows {
        out.push(message_from_row(db, row).await?);
    }
    Ok(out)
}

pub async fn insert_message(
    db: &DatabaseConnection,
    conversation_id: Uuid,
    role: MessageRole,
    content: String,
) -> Result<messages::Model> {
    let row = messages::ActiveModel {
        id: Set(Uuid::new_v4()),
        conversation_id: Set(conversation_id),
        role: Set(role_to_str(role).into()),
        content: Set(content),
        created_at: Set(Utc::now().into()),
    }
    .insert(db)
    .await?;
    touch_conversation(db, conversation_id).await?;
    Ok(row)
}

pub async fn persist_trace(
    db: &DatabaseConnection,
    message_id: Uuid,
    trace: &SwarmTrace,
) -> Result<()> {
    swarm_traces::ActiveModel {
        id: Set(trace.id),
        message_id: Set(message_id),
        mode: Set(trace.mode.as_str().into()),
        orchestrator_model: Set(if trace.planning_model.is_empty() {
            trace.orchestrator_model.clone()
        } else {
            trace.planning_model.clone()
        }),
        planning_model: Set(if trace.planning_model.is_empty() {
            trace.orchestrator_model.clone()
        } else {
            trace.planning_model.clone()
        }),
        synthesis_model: Set(trace.synthesis_model.clone()),
        single_model: Set(trace.single_model.clone()),
        plan_json: Set(serde_json::to_value(&trace.plan).unwrap_or_default()),
        total_latency_ms: Set(trace.total_latency_ms),
        created_at: Set(trace.created_at.into()),
    }
    .insert(db)
    .await?;
    for step in &trace.steps {
        swarm_steps::ActiveModel {
            id: Set(step.id),
            trace_id: Set(trace.id),
            round: Set(step.round),
            kind: Set(kind_to_str(step.kind).into()),
            model: Set(step.model.clone()),
            role: Set(step.role.clone()),
            content: Set(step.content.clone()),
            latency_ms: Set(step.latency_ms),
            prompt_tokens: Set(step.prompt_tokens),
            completion_tokens: Set(step.completion_tokens),
            created_at: Set(Utc::now().into()),
        }
        .insert(db)
        .await?;
    }
    Ok(())
}

pub async fn list_api_keys(db: &DatabaseConnection) -> Result<Vec<ApiKeyRecord>> {
    let user = ensure_local_owner(db).await?;
    let rows = api_keys::Entity::find()
        .filter(api_keys::Column::UserId.eq(user.id))
        .order_by_asc(api_keys::Column::CreatedAt)
        .all(db)
        .await?;
    Ok(rows.into_iter().map(api_key_from_row).collect())
}

pub async fn create_api_key(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    name: String,
    provider: ProviderKind,
    secret: String,
    base_url: Option<String>,
) -> Result<ApiKeyRecord> {
    let user = ensure_local_owner(db).await?;
    let now = Utc::now();
    let ciphertext = cipher.encrypt(&secret).map_err(|e| Error::Message(e))?;
    let row = api_keys::ActiveModel {
        id: Set(Uuid::new_v4()),
        user_id: Set(user.id),
        name: Set(name),
        provider: Set(provider.as_str().into()),
        base_url: Set(base_url),
        secret_ciphertext: Set(ciphertext),
        enabled: Set(true),
        last_tested_at: Set(None),
        last_test_ok: Set(None),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
    }
    .insert(db)
    .await?;
    Ok(api_key_from_row(row))
}

pub async fn update_api_key(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    id: Uuid,
    name: Option<String>,
    secret: Option<String>,
    base_url: Option<String>,
    enabled: Option<bool>,
) -> Result<ApiKeyRecord> {
    let row = api_keys::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| Error::NotFound)?;
    let mut active: api_keys::ActiveModel = row.into();
    if let Some(name) = name {
        active.name = Set(name);
    }
    if let Some(secret) = secret {
        active.secret_ciphertext = Set(cipher.encrypt(&secret).map_err(Error::Message)?);
    }
    if base_url.is_some() {
        active.base_url = Set(base_url);
    }
    if let Some(enabled) = enabled {
        active.enabled = Set(enabled);
    }
    active.updated_at = Set(Utc::now().into());
    Ok(api_key_from_row(active.update(db).await?))
}

pub async fn delete_api_key(db: &DatabaseConnection, id: Uuid) -> Result<()> {
    api_keys::Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

pub async fn mark_api_key_test(
    db: &DatabaseConnection,
    id: Uuid,
    ok: bool,
) -> Result<ApiKeyRecord> {
    let row = api_keys::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| Error::NotFound)?;
    let mut active: api_keys::ActiveModel = row.into();
    active.last_tested_at = Set(Some(Utc::now().into()));
    active.last_test_ok = Set(Some(ok));
    active.updated_at = Set(Utc::now().into());
    Ok(api_key_from_row(active.update(db).await?))
}

pub async fn decrypt_api_key(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    id: Uuid,
) -> Result<(api_keys::Model, String)> {
    let row = api_keys::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| Error::NotFound)?;
    let secret = cipher
        .decrypt(&row.secret_ciphertext)
        .map_err(Error::Message)?;
    Ok((row, secret))
}

pub async fn enabled_api_keys(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
) -> Result<Vec<(api_keys::Model, String)>> {
    let user = ensure_local_owner(db).await?;
    let rows = api_keys::Entity::find()
        .filter(api_keys::Column::UserId.eq(user.id))
        .filter(api_keys::Column::Enabled.eq(true))
        .all(db)
        .await?;
    let mut out = Vec::new();
    for row in rows {
        let secret = cipher
            .decrypt(&row.secret_ciphertext)
            .map_err(Error::Message)?;
        out.push((row, secret));
    }
    Ok(out)
}

pub async fn list_subscriptions(db: &DatabaseConnection) -> Result<Vec<SubscriptionRecord>> {
    let user = ensure_local_owner(db).await?;
    let rows = subscriptions::Entity::find()
        .filter(subscriptions::Column::UserId.eq(user.id))
        .all(db)
        .await?;
    let mut openai = disconnected(SubscriptionProvider::OpenAi, false);
    let mut xai = disconnected(SubscriptionProvider::Xai, true);
    for row in rows {
        let rec = subscription_from_row(&row);
        match rec.provider {
            SubscriptionProvider::OpenAi => openai = rec,
            SubscriptionProvider::Xai => xai = rec,
        }
    }
    Ok(vec![openai, xai])
}

pub async fn upsert_subscription(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    provider: SubscriptionProvider,
    status: SubscriptionStatus,
    account_label: Option<String>,
    tokens_json: Option<String>,
    metadata: Option<serde_json::Value>,
) -> Result<SubscriptionRecord> {
    let user = ensure_local_owner(db).await?;
    let provider_str = match provider {
        SubscriptionProvider::OpenAi => "openai",
        SubscriptionProvider::Xai => "xai",
    };
    let existing = subscriptions::Entity::find()
        .filter(subscriptions::Column::UserId.eq(user.id))
        .filter(subscriptions::Column::Provider.eq(provider_str))
        .one(db)
        .await?;
    let ciphertext = match tokens_json {
        Some(tokens) => Some(cipher.encrypt(&tokens).map_err(Error::Message)?),
        None => None,
    };
    let now = Utc::now();
    let row = if let Some(existing) = existing {
        let mut active: subscriptions::ActiveModel = existing.into();
        active.status = Set(status_to_str(status).into());
        active.account_label = Set(account_label);
        if ciphertext.is_some() {
            active.token_ciphertext = Set(ciphertext);
        }
        if status == SubscriptionStatus::Disconnected {
            active.token_ciphertext = Set(None);
        }
        active.metadata_json = Set(metadata);
        active.updated_at = Set(now.into());
        active.update(db).await?
    } else {
        subscriptions::ActiveModel {
            id: Set(Uuid::new_v4()),
            user_id: Set(user.id),
            provider: Set(provider_str.into()),
            status: Set(status_to_str(status).into()),
            account_label: Set(account_label),
            token_ciphertext: Set(ciphertext),
            metadata_json: Set(metadata),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
        }
        .insert(db)
        .await?
    };
    Ok(subscription_from_row(&row))
}

pub async fn subscription_tokens(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    provider: SubscriptionProvider,
) -> Result<Option<String>> {
    let user = ensure_local_owner(db).await?;
    let provider_str = match provider {
        SubscriptionProvider::OpenAi => "openai",
        SubscriptionProvider::Xai => "xai",
    };
    let row = subscriptions::Entity::find()
        .filter(subscriptions::Column::UserId.eq(user.id))
        .filter(subscriptions::Column::Provider.eq(provider_str))
        .one(db)
        .await?;
    match row.and_then(|r| r.token_ciphertext) {
        Some(ct) => Ok(Some(cipher.decrypt(&ct).map_err(Error::Message)?)),
        None => Ok(None),
    }
}

pub async fn save_oauth_pending(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    provider: &str,
    state: &str,
    payload: &str,
) -> Result<()> {
    oauth_pending::ActiveModel {
        id: Set(Uuid::new_v4()),
        provider: Set(provider.into()),
        state: Set(state.into()),
        payload_ciphertext: Set(cipher.encrypt(payload).map_err(Error::Message)?),
        created_at: Set(Utc::now().into()),
    }
    .insert(db)
    .await?;
    Ok(())
}

pub async fn take_oauth_pending(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    state: &str,
) -> Result<Option<(String, String)>> {
    let row = oauth_pending::Entity::find()
        .filter(oauth_pending::Column::State.eq(state))
        .one(db)
        .await?;
    if let Some(row) = row {
        let payload = cipher
            .decrypt(&row.payload_ciphertext)
            .map_err(Error::Message)?;
        let provider = row.provider.clone();
        oauth_pending::Entity::delete_by_id(row.id).exec(db).await?;
        Ok(Some((provider, payload)))
    } else {
        Ok(None)
    }
}

pub async fn host_id(db: &DatabaseConnection) -> Result<String> {
    let user = ensure_local_owner(db).await?;
    Ok(ensure_settings(db, user.id).await?.host_id)
}

fn conversation_from_row(row: conversations::Model) -> Conversation {
    Conversation {
        id: row.id,
        user_id: row.user_id,
        title: row.title,
        created_at: row.created_at.into(),
        updated_at: row.updated_at.into(),
    }
}

async fn message_from_row(db: &DatabaseConnection, row: messages::Model) -> Result<Message> {
    let trace = load_trace_for_message(db, row.id).await?;
    Ok(Message {
        id: row.id,
        conversation_id: row.conversation_id,
        role: parse_role(&row.role),
        content: row.content,
        created_at: row.created_at.into(),
        swarm_trace: trace,
    })
}

async fn load_trace_for_message(
    db: &DatabaseConnection,
    message_id: Uuid,
) -> Result<Option<SwarmTrace>> {
    let Some(trace) = swarm_traces::Entity::find()
        .filter(swarm_traces::Column::MessageId.eq(message_id))
        .one(db)
        .await?
    else {
        return Ok(None);
    };
    let steps = swarm_steps::Entity::find()
        .filter(swarm_steps::Column::TraceId.eq(trace.id))
        .order_by_asc(swarm_steps::Column::Round)
        .all(db)
        .await?;
    Ok(Some(SwarmTrace {
        id: trace.id,
        message_id: Some(trace.message_id),
        mode: SwarmMode::parse(&trace.mode).unwrap_or(SwarmMode::Direct),
        plan: serde_json::from_value(trace.plan_json).unwrap_or(
            braintrust_core::OrchestratorPlan {
                mode: SwarmMode::Direct,
                reason: String::new(),
                direct_model: None,
                participants: vec![],
            },
        ),
        orchestrator_model: trace.orchestrator_model.clone(),
        planning_model: first_nonempty(&[
            trace.planning_model.as_str(),
            trace.orchestrator_model.as_str(),
        ]),
        synthesis_model: trace.synthesis_model,
        single_model: trace.single_model.filter(|s| !s.is_empty()),
        steps: steps
            .into_iter()
            .map(|s| SwarmStep {
                id: s.id,
                round: s.round,
                kind: parse_kind(&s.kind),
                model: s.model,
                role: s.role,
                content: s.content,
                latency_ms: s.latency_ms,
                prompt_tokens: s.prompt_tokens,
                completion_tokens: s.completion_tokens,
            })
            .collect(),
        created_at: trace.created_at.into(),
        total_latency_ms: trace.total_latency_ms,
    }))
}

fn api_key_from_row(row: api_keys::Model) -> ApiKeyRecord {
    ApiKeyRecord {
        id: row.id,
        name: row.name,
        provider: ProviderKind::parse(&row.provider).unwrap_or(ProviderKind::Custom),
        base_url: row.base_url,
        enabled: row.enabled,
        last_tested_at: row.last_tested_at.map(Into::into),
        last_test_ok: row.last_test_ok,
        created_at: row.created_at.into(),
        updated_at: row.updated_at.into(),
    }
}

fn subscription_from_row(row: &subscriptions::Model) -> SubscriptionRecord {
    SubscriptionRecord {
        provider: if row.provider == "xai" {
            SubscriptionProvider::Xai
        } else {
            SubscriptionProvider::OpenAi
        },
        status: parse_status(&row.status),
        account_label: row.account_label.clone(),
        experimental: row.provider == "xai",
        updated_at: row.updated_at.into(),
    }
}

fn disconnected(provider: SubscriptionProvider, experimental: bool) -> SubscriptionRecord {
    SubscriptionRecord {
        provider,
        status: SubscriptionStatus::Disconnected,
        account_label: None,
        experimental,
        updated_at: Utc::now(),
    }
}

fn role_to_str(role: MessageRole) -> &'static str {
    match role {
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::System => "system",
    }
}

fn parse_role(value: &str) -> MessageRole {
    match value {
        "assistant" => MessageRole::Assistant,
        "system" => MessageRole::System,
        _ => MessageRole::User,
    }
}

fn kind_to_str(kind: TraceStepKind) -> &'static str {
    match kind {
        TraceStepKind::Plan => "plan",
        TraceStepKind::Draft => "draft",
        TraceStepKind::Critique => "critique",
        TraceStepKind::Refine => "refine",
        TraceStepKind::Candidate => "candidate",
        TraceStepKind::Judge => "judge",
        TraceStepKind::Synthesize => "synthesize",
        TraceStepKind::Final => "final",
    }
}

fn parse_kind(value: &str) -> TraceStepKind {
    match value {
        "draft" => TraceStepKind::Draft,
        "critique" => TraceStepKind::Critique,
        "refine" => TraceStepKind::Refine,
        "candidate" => TraceStepKind::Candidate,
        "judge" => TraceStepKind::Judge,
        "synthesize" => TraceStepKind::Synthesize,
        "final" => TraceStepKind::Final,
        _ => TraceStepKind::Plan,
    }
}

fn status_to_str(status: SubscriptionStatus) -> &'static str {
    match status {
        SubscriptionStatus::Disconnected => "disconnected",
        SubscriptionStatus::Pending => "pending",
        SubscriptionStatus::Connected => "connected",
        SubscriptionStatus::Error => "error",
    }
}

fn parse_status(value: &str) -> SubscriptionStatus {
    match value {
        "pending" => SubscriptionStatus::Pending,
        "connected" => SubscriptionStatus::Connected,
        "error" => SubscriptionStatus::Error,
        _ => SubscriptionStatus::Disconnected,
    }
}

#[allow(dead_code)]
fn _roster_type(_: RosterMember) {}
