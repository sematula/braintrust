use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use futures::future::join_all;
use uuid::Uuid;

use crate::provider::{
    ChatTurn, CompletionRequest, CompletionResponse, ModelClient, ProviderError,
};
use crate::settings::AppSettings;
use crate::stream::StreamEvent;
use crate::swarm::{
    ChatTarget, OrchestratorPlan, PlanParticipant, SwarmMode, SwarmResult, SwarmStep, SwarmTrace,
    TraceStepKind,
};

pub type EventSink = Arc<dyn Fn(StreamEvent) + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum SwarmError {
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error("swarm run was cancelled")]
    Cancelled,
}

pub struct SwarmEngine<C: ModelClient> {
    client: C,
}

impl<C: ModelClient> SwarmEngine<C> {
    pub fn new(client: C) -> Self {
        Self { client }
    }

    pub async fn run(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        sink: EventSink,
        cancelled: impl Fn() -> bool + Send + Sync,
    ) -> Result<SwarmResult, SwarmError> {
        self.run_with_target(
            run_id,
            settings,
            history,
            prompt,
            &ChatTarget::Braintrust,
            sink,
            cancelled,
        )
        .await
    }

    pub async fn run_with_target(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        target: &ChatTarget,
        sink: EventSink,
        cancelled: impl Fn() -> bool + Send + Sync,
    ) -> Result<SwarmResult, SwarmError> {
        match target {
            ChatTarget::Model { model } => {
                self.run_single_model(run_id, settings, history, prompt, model, sink, cancelled)
                    .await
            }
            ChatTarget::Braintrust => {
                self.run_braintrust(run_id, settings, history, prompt, sink, cancelled)
                    .await
            }
        }
    }

    async fn run_single_model(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        model: &str,
        sink: EventSink,
        cancelled: impl Fn() -> bool + Send + Sync,
    ) -> Result<SwarmResult, SwarmError> {
        let started = Instant::now();
        emit(
            &sink,
            StreamEvent::Status {
                run_id,
                stage: "direct".into(),
                detail: format!("Answering with {model}"),
                mode: Some(SwarmMode::Direct),
            },
        );
        if cancelled() {
            return Err(SwarmError::Cancelled);
        }

        let response = self
            .complete_streaming(run_id, model, history, prompt, 0.4, &sink)
            .await?;
        let plan = OrchestratorPlan {
            mode: SwarmMode::Direct,
            reason: format!("Single-model conversation with {model}."),
            direct_model: Some(model.to_string()),
            participants: vec![],
        };
        let mut steps = Vec::new();
        push_step(
            &mut steps,
            1,
            TraceStepKind::Draft,
            &response.model,
            Some("single"),
            &response.content,
            response.latency_ms,
            response.usage.prompt_tokens,
            response.usage.completion_tokens,
        );
        steps.push(SwarmStep {
            id: Uuid::new_v4(),
            round: 99,
            kind: TraceStepKind::Final,
            model: response.model.clone(),
            role: Some("final".into()),
            content: response.content.clone(),
            latency_ms: Some(started.elapsed().as_millis() as i64),
            prompt_tokens: None,
            completion_tokens: None,
        });

        let trace = SwarmTrace {
            id: Uuid::new_v4(),
            message_id: None,
            mode: SwarmMode::Direct,
            plan,
            orchestrator_model: settings.planning_model.clone(),
            planning_model: settings.planning_model.clone(),
            synthesis_model: settings.synthesis_model.clone(),
            single_model: Some(model.to_string()),
            steps,
            created_at: Utc::now(),
            total_latency_ms: Some(started.elapsed().as_millis() as i64),
        };
        emit(
            &sink,
            StreamEvent::Trace {
                run_id,
                trace: trace.clone(),
            },
        );
        Ok(SwarmResult {
            answer: response.content,
            trace,
        })
    }

    async fn run_braintrust(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        sink: EventSink,
        cancelled: impl Fn() -> bool + Send + Sync,
    ) -> Result<SwarmResult, SwarmError> {
        let started = Instant::now();
        emit(
            &sink,
            StreamEvent::Status {
                run_id,
                stage: "routing".into(),
                detail: "Asking the planning model to choose a swarm strategy".into(),
                mode: None,
            },
        );

        if cancelled() {
            return Err(SwarmError::Cancelled);
        }

        let plan = self.plan(settings, history, prompt).await?;
        emit(
            &sink,
            StreamEvent::Status {
                run_id,
                stage: "planned".into(),
                detail: plan.reason.clone(),
                mode: Some(plan.mode),
            },
        );

        let mut steps = vec![SwarmStep {
            id: Uuid::new_v4(),
            round: 0,
            kind: TraceStepKind::Plan,
            model: settings.planning_model.clone(),
            role: Some("planner".into()),
            content: serde_json::to_string_pretty(&plan).unwrap_or_else(|_| plan.reason.clone()),
            latency_ms: None,
            prompt_tokens: None,
            completion_tokens: None,
        }];

        let answer = match plan.mode {
            SwarmMode::Direct | SwarmMode::Auto => {
                self.run_direct(
                    run_id, settings, history, prompt, &plan, &mut steps, &sink, &cancelled,
                )
                .await?
            }
            SwarmMode::Collaborate => {
                self.run_collaborate(
                    run_id, settings, history, prompt, &plan, &mut steps, &sink, &cancelled,
                )
                .await?
            }
            SwarmMode::Compete => {
                self.run_compete(
                    run_id, settings, history, prompt, &plan, &mut steps, &sink, &cancelled,
                )
                .await?
            }
        };

        let final_model = match plan.mode {
            SwarmMode::Direct | SwarmMode::Auto => plan
                .direct_model
                .clone()
                .or_else(|| enabled_models(settings).into_iter().next())
                .unwrap_or_else(|| settings.planning_model.clone()),
            SwarmMode::Collaborate | SwarmMode::Compete => settings.synthesis_model.clone(),
        };

        steps.push(SwarmStep {
            id: Uuid::new_v4(),
            round: 99,
            kind: TraceStepKind::Final,
            model: final_model,
            role: Some("final".into()),
            content: answer.clone(),
            latency_ms: Some(started.elapsed().as_millis() as i64),
            prompt_tokens: None,
            completion_tokens: None,
        });

        let trace = SwarmTrace {
            id: Uuid::new_v4(),
            message_id: None,
            mode: plan.mode,
            plan,
            orchestrator_model: settings.planning_model.clone(),
            planning_model: settings.planning_model.clone(),
            synthesis_model: settings.synthesis_model.clone(),
            single_model: None,
            steps,
            created_at: Utc::now(),
            total_latency_ms: Some(started.elapsed().as_millis() as i64),
        };

        emit(
            &sink,
            StreamEvent::Trace {
                run_id,
                trace: trace.clone(),
            },
        );

        Ok(SwarmResult { answer, trace })
    }

    async fn plan(
        &self,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
    ) -> Result<OrchestratorPlan, SwarmError> {
        if settings.default_mode != SwarmMode::Auto {
            return Ok(forced_plan(settings, prompt));
        }

        let roster = enabled_models(settings);
        let mut messages = history.to_vec();
        messages.push(ChatTurn {
            role: "system".into(),
            content: orchestrator_instructions(&roster),
        });
        messages.push(ChatTurn {
            role: "user".into(),
            content: prompt.to_string(),
        });

        match self
            .client
            .complete(CompletionRequest {
                model: settings.planning_model.clone(),
                messages,
                temperature: Some(0.1),
            })
            .await
        {
            Ok(response) => Ok(parse_plan(&response.content, settings, prompt)),
            Err(_) => Ok(heuristic_plan(settings, prompt)),
        }
    }

    async fn run_direct(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        plan: &OrchestratorPlan,
        steps: &mut Vec<SwarmStep>,
        sink: &EventSink,
        cancelled: &impl Fn() -> bool,
    ) -> Result<String, SwarmError> {
        if cancelled() {
            return Err(SwarmError::Cancelled);
        }
        let model = plan
            .direct_model
            .clone()
            .or_else(|| enabled_models(settings).into_iter().next())
            .unwrap_or_else(|| settings.planning_model.clone());
        emit(
            sink,
            StreamEvent::Status {
                run_id,
                stage: "direct".into(),
                detail: format!("Answering directly with {model}"),
                mode: Some(SwarmMode::Direct),
            },
        );
        let response = self
            .complete_streaming(run_id, &model, history, prompt, 0.4, sink)
            .await?;
        push_step(
            steps,
            1,
            TraceStepKind::Draft,
            &response.model,
            Some("direct"),
            &response.content,
            response.latency_ms,
            response.usage.prompt_tokens,
            response.usage.completion_tokens,
        );
        Ok(response.content)
    }

    async fn run_collaborate(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        plan: &OrchestratorPlan,
        steps: &mut Vec<SwarmStep>,
        sink: &EventSink,
        cancelled: &impl Fn() -> bool,
    ) -> Result<String, SwarmError> {
        let participants = if plan.participants.is_empty() {
            default_participants(settings)
        } else {
            plan.participants.clone()
        };

        emit(
            sink,
            StreamEvent::Status {
                run_id,
                stage: "collaborate".into(),
                detail: "Collecting complementary drafts from the roster".into(),
                mode: Some(SwarmMode::Collaborate),
            },
        );

        if cancelled() {
            return Err(SwarmError::Cancelled);
        }

        let futures = participants.iter().map(|participant| {
            let role_prompt = format!(
                "You are contributing as **{}**. Answer the user thoroughly from that angle.\n\nUser prompt:\n{prompt}",
                participant.role
            );
            let model = participant.model.clone();
            async move {
                self.complete_with_history(&model, history, &role_prompt, 0.5)
                    .await
            }
        });
        let results = join_all(futures).await;
        if cancelled() {
            return Err(SwarmError::Cancelled);
        }

        let mut drafts = Vec::new();
        for (participant, result) in participants.iter().zip(results) {
            let response = result?;
            push_step(
                steps,
                1,
                TraceStepKind::Draft,
                &response.model,
                Some(&participant.role),
                &response.content,
                response.latency_ms,
                response.usage.prompt_tokens,
                response.usage.completion_tokens,
            );
            drafts.push((participant.clone(), response.content));
        }

        emit(
            sink,
            StreamEvent::Status {
                run_id,
                stage: "critique".into(),
                detail: "Cross-critiquing drafts".into(),
                mode: Some(SwarmMode::Collaborate),
            },
        );

        let draft_block = drafts
            .iter()
            .map(|(p, text)| format!("### {} ({})\n{text}", p.role, p.model))
            .collect::<Vec<_>>()
            .join("\n\n");

        let critic_model = participants
            .first()
            .map(|p| p.model.clone())
            .unwrap_or_else(|| settings.planning_model.clone());
        let critique_prompt = format!(
            "Cross-critique these complementary drafts for the user prompt below. Note gaps, contradictions, and the strongest ideas.\n\nUser prompt:\n{prompt}\n\nDrafts:\n{draft_block}"
        );
        let critique = self
            .complete_with_history(&critic_model, history, &critique_prompt, 0.3)
            .await?;
        push_step(
            steps,
            2,
            TraceStepKind::Critique,
            &critique.model,
            Some("critic"),
            &critique.content,
            critique.latency_ms,
            critique.usage.prompt_tokens,
            critique.usage.completion_tokens,
        );

        emit(
            sink,
            StreamEvent::Status {
                run_id,
                stage: "refine".into(),
                detail: format!(
                    "Refining a single synthesized answer with {}",
                    settings.synthesis_model
                ),
                mode: Some(SwarmMode::Collaborate),
            },
        );

        let refine_prompt = format!(
            "Produce the final answer for the user. Use the drafts and critique. Write a clean standalone answer with no meta commentary about the swarm.\n\nUser prompt:\n{prompt}\n\nDrafts:\n{draft_block}\n\nCritique:\n{}",
            critique.content
        );
        let refined = self
            .complete_streaming(
                run_id,
                &settings.synthesis_model,
                history,
                &refine_prompt,
                0.3,
                sink,
            )
            .await?;
        push_step(
            steps,
            3,
            TraceStepKind::Refine,
            &refined.model,
            Some("synthesizer"),
            &refined.content,
            refined.latency_ms,
            refined.usage.prompt_tokens,
            refined.usage.completion_tokens,
        );
        Ok(refined.content)
    }

    async fn run_compete(
        &self,
        run_id: Uuid,
        settings: &AppSettings,
        history: &[ChatTurn],
        prompt: &str,
        plan: &OrchestratorPlan,
        steps: &mut Vec<SwarmStep>,
        sink: &EventSink,
        cancelled: &impl Fn() -> bool,
    ) -> Result<String, SwarmError> {
        let participants = if plan.participants.is_empty() {
            default_participants(settings)
        } else {
            plan.participants.clone()
        };

        emit(
            sink,
            StreamEvent::Status {
                run_id,
                stage: "compete".into(),
                detail: "Collecting independent candidate answers".into(),
                mode: Some(SwarmMode::Compete),
            },
        );

        if cancelled() {
            return Err(SwarmError::Cancelled);
        }

        let futures = participants.iter().map(|participant| {
            let model = participant.model.clone();
            async move {
                self.complete_with_history(&model, history, prompt, 0.6)
                    .await
            }
        });
        let results = join_all(futures).await;
        if cancelled() {
            return Err(SwarmError::Cancelled);
        }

        let mut candidates = Vec::new();
        for (participant, result) in participants.iter().zip(results) {
            let response = result?;
            push_step(
                steps,
                1,
                TraceStepKind::Candidate,
                &response.model,
                Some(&participant.role),
                &response.content,
                response.latency_ms,
                response.usage.prompt_tokens,
                response.usage.completion_tokens,
            );
            candidates.push((participant.clone(), response.content));
        }

        emit(
            sink,
            StreamEvent::Status {
                run_id,
                stage: "judge".into(),
                detail: format!(
                    "Judging candidates and synthesizing the strongest answer with {}",
                    settings.synthesis_model
                ),
                mode: Some(SwarmMode::Compete),
            },
        );

        let candidate_block = candidates
            .iter()
            .enumerate()
            .map(|(i, (p, text))| format!("### Candidate {} ({})\n{text}", i + 1, p.model))
            .collect::<Vec<_>>()
            .join("\n\n");
        let judge_prompt = format!(
            "Judge these independent candidate answers. Then write the strongest final answer for the user as a clean standalone response with no meta commentary.\n\nUser prompt:\n{prompt}\n\n{candidate_block}"
        );
        let judged = self
            .complete_streaming(
                run_id,
                &settings.synthesis_model,
                history,
                &judge_prompt,
                0.2,
                sink,
            )
            .await?;
        push_step(
            steps,
            2,
            TraceStepKind::Judge,
            &judged.model,
            Some("judge"),
            &judged.content,
            judged.latency_ms,
            judged.usage.prompt_tokens,
            judged.usage.completion_tokens,
        );
        push_step(
            steps,
            3,
            TraceStepKind::Synthesize,
            &judged.model,
            Some("synthesizer"),
            &judged.content,
            judged.latency_ms,
            None,
            None,
        );
        Ok(judged.content)
    }

    async fn complete_with_history(
        &self,
        model: &str,
        history: &[ChatTurn],
        prompt: &str,
        temperature: f32,
    ) -> Result<CompletionResponse, SwarmError> {
        let mut messages = history.to_vec();
        messages.push(ChatTurn {
            role: "user".into(),
            content: prompt.to_string(),
        });
        Ok(self
            .client
            .complete(CompletionRequest {
                model: model.to_string(),
                messages,
                temperature: Some(temperature),
            })
            .await?)
    }

    async fn complete_streaming(
        &self,
        run_id: Uuid,
        model: &str,
        history: &[ChatTurn],
        prompt: &str,
        temperature: f32,
        sink: &EventSink,
    ) -> Result<CompletionResponse, SwarmError> {
        let mut messages = history.to_vec();
        messages.push(ChatTurn {
            role: "user".into(),
            content: prompt.to_string(),
        });
        let sink = sink.clone();
        Ok(self
            .client
            .complete_stream(
                CompletionRequest {
                    model: model.to_string(),
                    messages,
                    temperature: Some(temperature),
                },
                &move |delta: &str| {
                    if !delta.is_empty() {
                        sink(StreamEvent::Token {
                            run_id,
                            delta: delta.to_string(),
                        });
                    }
                },
            )
            .await?)
    }
}

fn emit(sink: &EventSink, event: StreamEvent) {
    sink(event);
}

fn enabled_models(settings: &AppSettings) -> Vec<String> {
    settings
        .roster
        .iter()
        .filter(|m| m.enabled)
        .map(|m| m.model.clone())
        .collect()
}

fn default_participants(settings: &AppSettings) -> Vec<PlanParticipant> {
    settings
        .roster
        .iter()
        .filter(|m| m.enabled)
        .map(|m| PlanParticipant {
            model: m.model.clone(),
            role: m.display_name.clone(),
        })
        .collect()
}

fn forced_plan(settings: &AppSettings, prompt: &str) -> OrchestratorPlan {
    let mut plan = heuristic_plan(settings, prompt);
    plan.mode = settings.default_mode;
    plan.reason = format!(
        "Default mode is set to {}; planning model routing was skipped.",
        settings.default_mode.as_str()
    );
    if plan.mode == SwarmMode::Direct {
        plan.participants.clear();
    }
    plan
}

pub fn heuristic_plan(settings: &AppSettings, prompt: &str) -> OrchestratorPlan {
    let trimmed = prompt.trim();
    let simple = trimmed.len() < 80 && !trimmed.contains('\n') && !trimmed.contains("```");
    let models = enabled_models(settings);
    if simple || models.len() < 2 {
        OrchestratorPlan {
            mode: SwarmMode::Direct,
            reason: "Prompt looks simple enough for a direct answer.".into(),
            direct_model: models.first().cloned(),
            participants: vec![],
        }
    } else if trimmed.to_ascii_lowercase().contains(" vs ")
        || trimmed.to_ascii_lowercase().contains("compare")
        || trimmed.to_ascii_lowercase().contains("which is better")
    {
        OrchestratorPlan {
            mode: SwarmMode::Compete,
            reason: "Prompt asks for comparison or a strongest answer among alternatives.".into(),
            direct_model: None,
            participants: default_participants(settings),
        }
    } else {
        OrchestratorPlan {
            mode: SwarmMode::Collaborate,
            reason: "Prompt benefits from complementary roles, critique, and refinement.".into(),
            direct_model: None,
            participants: default_participants(settings),
        }
    }
}

pub fn parse_plan(raw: &str, settings: &AppSettings, prompt: &str) -> OrchestratorPlan {
    let json_slice = extract_json(raw).unwrap_or(raw);
    if let Ok(mut plan) = serde_json::from_str::<OrchestratorPlan>(json_slice) {
        if plan.mode == SwarmMode::Auto {
            plan.mode = heuristic_plan(settings, prompt).mode;
        }
        if plan.participants.is_empty() && plan.mode != SwarmMode::Direct {
            plan.participants = default_participants(settings);
        }
        return plan;
    }
    heuristic_plan(settings, prompt)
}

fn extract_json(raw: &str) -> Option<&str> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    (end > start).then_some(&raw[start..=end])
}

fn orchestrator_instructions(roster: &[String]) -> String {
    format!(
        "You are the Braintrust orchestrator. Inspect the user prompt and conversation context, then reply with JSON only using this shape:\n{{\"mode\":\"direct|collaborate|compete\",\"reason\":\"...\",\"direct_model\":\"optional model id\",\"participants\":[{{\"model\":\"...\",\"role\":\"...\"}}]}}\nUse direct for simple or trivial prompts. Use collaborate when complementary roles, critique, and refinement will help. Use compete when independent candidate answers should be judged. Available roster models: {}.",
        roster.join(", ")
    )
}

fn push_step(
    steps: &mut Vec<SwarmStep>,
    round: i32,
    kind: TraceStepKind,
    model: &str,
    role: Option<&str>,
    content: &str,
    latency_ms: i64,
    prompt_tokens: Option<i32>,
    completion_tokens: Option<i32>,
) {
    steps.push(SwarmStep {
        id: Uuid::new_v4(),
        round,
        kind,
        model: model.to_string(),
        role: role.map(str::to_string),
        content: content.to_string(),
        latency_ms: Some(latency_ms),
        prompt_tokens,
        completion_tokens,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{CompletionResponse, TokenUsage};
    use crate::settings::AppSettings;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    struct ScriptedClient {
        replies: Mutex<Vec<String>>,
        calls: Mutex<Vec<String>>,
        delay_ms: u64,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
        stream_chunks: bool,
    }

    impl ScriptedClient {
        fn queued(replies: Vec<String>) -> Self {
            Self {
                replies: Mutex::new(replies),
                calls: Mutex::new(Vec::new()),
                delay_ms: 0,
                in_flight: AtomicUsize::new(0),
                max_in_flight: AtomicUsize::new(0),
                stream_chunks: false,
            }
        }

        fn prompt_aware() -> Self {
            Self {
                replies: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                delay_ms: 0,
                in_flight: AtomicUsize::new(0),
                max_in_flight: AtomicUsize::new(0),
                stream_chunks: false,
            }
        }

        fn record(&self, model: &str) {
            self.calls.lock().unwrap().push(model.to_string());
        }

        fn next_content(&self, request: &CompletionRequest) -> String {
            let mut replies = self.replies.lock().unwrap();
            if !replies.is_empty() {
                return replies.remove(0);
            }
            drop(replies);
            let last = request
                .messages
                .last()
                .map(|m| m.content.as_str())
                .unwrap_or("");
            let is_plan = request
                .messages
                .iter()
                .any(|m| m.content.contains("Braintrust orchestrator"));
            if is_plan {
                return r#"{"mode":"direct","reason":"trivial","direct_model":"grok-4","participants":[]}"#
                    .into();
            }
            if last.contains("Cross-critique") {
                return "critique".into();
            }
            if last.contains("Produce the final answer") {
                return "refined answer".into();
            }
            if last.contains("Judge these independent") {
                return "winning synthesis".into();
            }
            format!("draft:{}", request.model)
        }
    }

    #[async_trait]
    impl ModelClient for ScriptedClient {
        async fn complete(
            &self,
            request: CompletionRequest,
        ) -> Result<CompletionResponse, ProviderError> {
            self.record(&request.model);
            let current = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(current, Ordering::SeqCst);
            if self.delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
            }
            let content = self.next_content(&request);
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            Ok(CompletionResponse {
                model: request.model,
                content,
                latency_ms: 5,
                usage: TokenUsage {
                    prompt_tokens: Some(3),
                    completion_tokens: Some(4),
                },
            })
        }

        async fn complete_stream(
            &self,
            request: CompletionRequest,
            on_token: crate::provider::TokenCallback<'_>,
        ) -> Result<CompletionResponse, ProviderError> {
            let response = self.complete(request).await?;
            if self.stream_chunks {
                for chunk in response.content.as_bytes().chunks(4) {
                    on_token(std::str::from_utf8(chunk).unwrap_or(""));
                }
            } else if !response.content.is_empty() {
                on_token(&response.content);
            }
            Ok(response)
        }
    }

    fn sink() -> EventSink {
        Arc::new(|_| {})
    }

    fn collecting_sink() -> (EventSink, Arc<Mutex<Vec<StreamEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = events.clone();
        let sink = Arc::new(move |event| captured.lock().unwrap().push(event));
        (sink, events)
    }

    #[test]
    fn heuristic_routes_simple_prompts_direct() {
        let settings = AppSettings::default();
        let plan = heuristic_plan(&settings, "Hello");
        assert_eq!(plan.mode, SwarmMode::Direct);
    }

    #[test]
    fn heuristic_routes_compare_prompts_compete() {
        let settings = AppSettings::default();
        let plan = heuristic_plan(
            &settings,
            "Compare Rust vs Go for a long-running API server with lots of operational details, failure modes, and staffing tradeoffs",
        );
        assert_eq!(plan.mode, SwarmMode::Compete);
    }

    #[test]
    fn parse_plan_reads_orchestrator_json() {
        let settings = AppSettings::default();
        let raw = r#"{"mode":"collaborate","reason":"needs roles","direct_model":null,"participants":[{"model":"grok-4","role":"skeptic"}]}"#;
        let plan = parse_plan(raw, &settings, "design a cache");
        assert_eq!(plan.mode, SwarmMode::Collaborate);
        assert_eq!(plan.participants[0].role, "skeptic");
    }

    #[tokio::test]
    async fn direct_mode_returns_single_model_answer() {
        let mut settings = AppSettings::default();
        settings.default_mode = SwarmMode::Direct;
        let client = ScriptedClient::queued(vec!["direct answer".into()]);
        let engine = SwarmEngine::new(client);
        let result = engine
            .run(Uuid::new_v4(), &settings, &[], "Hi", sink(), || false)
            .await
            .unwrap();
        assert_eq!(result.answer, "direct answer");
        assert_eq!(result.trace.mode, SwarmMode::Direct);
        assert!(result
            .trace
            .steps
            .iter()
            .any(|s| s.kind == TraceStepKind::Draft));
    }

    #[tokio::test]
    async fn collaborate_mode_collects_drafts_critique_and_refine() {
        let mut settings = AppSettings::default();
        settings.default_mode = SwarmMode::Collaborate;
        settings.roster.truncate(2);
        settings.synthesis_model = "synth-model".into();
        let client = ScriptedClient::prompt_aware();
        let engine = SwarmEngine::new(client);
        let result = engine
            .run(
                Uuid::new_v4(),
                &settings,
                &[],
                "Design a durable job queue with retries and dead letter handling",
                sink(),
                || false,
            )
            .await
            .unwrap();
        assert_eq!(result.answer, "refined answer");
        assert_eq!(result.trace.mode, SwarmMode::Collaborate);
        assert!(result
            .trace
            .steps
            .iter()
            .any(|s| s.kind == TraceStepKind::Critique));
        let refine = result
            .trace
            .steps
            .iter()
            .find(|s| s.kind == TraceStepKind::Refine)
            .unwrap();
        assert_eq!(refine.model, "synth-model");
        assert_eq!(result.trace.synthesis_model, "synth-model");
    }

    #[tokio::test]
    async fn collaborate_drafts_run_concurrently_in_roster_order() {
        let mut settings = AppSettings::default();
        settings.default_mode = SwarmMode::Collaborate;
        settings.roster.truncate(2);
        let mut client = ScriptedClient::prompt_aware();
        client.delay_ms = 100;
        let engine = SwarmEngine::new(client);
        let started = std::time::Instant::now();
        let result = engine
            .run(
                Uuid::new_v4(),
                &settings,
                &[],
                "Design a durable job queue with retries and dead letter handling",
                sink(),
                || false,
            )
            .await
            .unwrap();
        let elapsed = started.elapsed();
        let drafts: Vec<_> = result
            .trace
            .steps
            .iter()
            .filter(|s| s.kind == TraceStepKind::Draft)
            .collect();
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].model, "grok-4");
        assert_eq!(drafts[1].model, "gpt-4.1");
        assert!(
            elapsed < Duration::from_millis(350),
            "drafts should overlap; elapsed {elapsed:?}"
        );
        assert!(engine.client.max_in_flight.load(Ordering::SeqCst) >= 2);
    }

    #[tokio::test]
    async fn compete_mode_judges_independent_candidates() {
        let mut settings = AppSettings::default();
        settings.default_mode = SwarmMode::Compete;
        settings.roster.truncate(2);
        settings.synthesis_model = "judge-model".into();
        let client = ScriptedClient::prompt_aware();
        let engine = SwarmEngine::new(client);
        let result = engine
            .run(
                Uuid::new_v4(),
                &settings,
                &[],
                "Which database is better for this workload and why, with tradeoffs",
                sink(),
                || false,
            )
            .await
            .unwrap();
        assert_eq!(result.answer, "winning synthesis");
        assert_eq!(result.trace.mode, SwarmMode::Compete);
        let candidates = result
            .trace
            .steps
            .iter()
            .filter(|s| s.kind == TraceStepKind::Candidate)
            .count();
        assert_eq!(candidates, 2);
        let judge = result
            .trace
            .steps
            .iter()
            .find(|s| s.kind == TraceStepKind::Judge)
            .unwrap();
        assert_eq!(judge.model, "judge-model");
    }

    #[tokio::test]
    async fn auto_mode_uses_planning_model() {
        let mut settings = AppSettings::default();
        settings.planning_model = "planner-model".into();
        settings.orchestrator_model = "planner-model".into();
        let client = ScriptedClient::queued(vec![
            r#"{"mode":"direct","reason":"trivial","direct_model":"grok-4","participants":[]}"#
                .into(),
            "hello there".into(),
        ]);
        let engine = SwarmEngine::new(client);
        let result = engine
            .run(Uuid::new_v4(), &settings, &[], "Hi", sink(), || false)
            .await
            .unwrap();
        assert_eq!(result.trace.mode, SwarmMode::Direct);
        assert_eq!(result.answer, "hello there");
        assert_eq!(result.trace.planning_model, "planner-model");
        assert_eq!(
            result.trace.steps[0].model, "planner-model",
            "plan step should record the planning model"
        );
        assert_eq!(engine.client.calls.lock().unwrap()[0], "planner-model");
    }

    #[tokio::test]
    async fn single_model_target_skips_planner_and_streams_tokens() {
        let settings = AppSettings::default();
        let mut client = ScriptedClient::queued(vec!["hello from grok".into()]);
        client.stream_chunks = true;
        let engine = SwarmEngine::new(client);
        let (sink, events) = collecting_sink();
        let result = engine
            .run_with_target(
                Uuid::new_v4(),
                &settings,
                &[],
                "Hi",
                &ChatTarget::Model {
                    model: "grok-4".into(),
                },
                sink,
                || false,
            )
            .await
            .unwrap();
        assert_eq!(result.answer, "hello from grok");
        assert_eq!(result.trace.single_model.as_deref(), Some("grok-4"));
        assert!(result.trace.is_single_model());
        assert_eq!(engine.client.calls.lock().unwrap().as_slice(), ["grok-4"]);
        let tokens: String = events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                StreamEvent::Token { delta, .. } => Some(delta.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(tokens, "hello from grok");
        let token_events = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, StreamEvent::Token { .. }))
            .count();
        assert!(token_events > 1, "expected chunked token events");
    }

    #[tokio::test]
    async fn braintrust_direct_streams_final_tokens() {
        let mut settings = AppSettings::default();
        settings.default_mode = SwarmMode::Direct;
        let mut client = ScriptedClient::queued(vec!["streamed direct".into()]);
        client.stream_chunks = true;
        let engine = SwarmEngine::new(client);
        let (sink, events) = collecting_sink();
        let result = engine
            .run(Uuid::new_v4(), &settings, &[], "Hi", sink, || false)
            .await
            .unwrap();
        assert_eq!(result.answer, "streamed direct");
        let tokens: String = events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                StreamEvent::Token { delta, .. } => Some(delta.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(tokens, "streamed direct");
    }

    #[tokio::test]
    async fn collaborate_and_compete_stream_final_tokens() {
        for mode in [SwarmMode::Collaborate, SwarmMode::Compete] {
            let mut settings = AppSettings::default();
            settings.default_mode = mode;
            settings.roster.truncate(2);
            let mut client = ScriptedClient::prompt_aware();
            client.stream_chunks = true;
            let engine = SwarmEngine::new(client);
            let (sink, events) = collecting_sink();
            let result = engine
                .run(
                    Uuid::new_v4(),
                    &settings,
                    &[],
                    "Design a durable job queue with retries and dead letter handling for compare",
                    sink,
                    || false,
                )
                .await
                .unwrap();
            let tokens: String = events
                .lock()
                .unwrap()
                .iter()
                .filter_map(|e| match e {
                    StreamEvent::Token { delta, .. } => Some(delta.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(tokens, result.answer);
            assert!(!tokens.is_empty());
        }
    }
}
