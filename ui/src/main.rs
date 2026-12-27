mod api;

use braintrust_core::{
    ApiKeyRecord, AppSettings, ChatTarget, ConversationSummary, CreateApiKeyRequest, Message,
    MessageRole, ProviderKind, StreamEvent, SubscriptionProvider, SubscriptionStatus, SwarmMode,
    RECOMMENDED_PLANNING_MODELS, RECOMMENDED_SYNTHESIS_MODELS,
};
use dioxus::prelude::*;
use pulldown_cmark::{html, Options, Parser};
use uuid::Uuid;

fn main() {
    dioxus::launch(App);
}

#[derive(Clone, PartialEq)]
enum Screen {
    Chat,
    Settings,
}

#[component]
fn App() -> Element {
    let mut screen = use_signal(|| Screen::Chat);
    let mut sidebar_open = use_signal(|| false);
    let mut conversations = use_signal(Vec::<ConversationSummary>::new);
    let mut active = use_signal(|| None::<Uuid>);
    let mut messages = use_signal(Vec::<Message>::new);
    let mut query = use_signal(String::new);
    let mut draft = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut running = use_signal(|| None::<Uuid>);
    let mut error = use_signal(|| None::<String>);
    let mut settings = use_signal(AppSettings::default);
    let mut chat_target = use_signal(ChatTarget::default);
    let mut live_answer = use_signal(String::new);
    let mut live_single = use_signal(|| false);

    let refresh_conversations = move || {
        let q = query();
        spawn(async move {
            match api::list_conversations(&q).await {
                Ok(list) => conversations.set(list),
                Err(err) => error.set(Some(err)),
            }
        });
    };

    use_effect(move || {
        refresh_conversations();
        spawn(async move {
            if let Ok(s) = api::load_settings().await {
                settings.set(s);
            }
        });
    });

    use_effect(move || {
        let _ = messages();
        let _ = live_answer();
        scroll_thread_to_end();
    });

    let load_messages = move |id: Uuid| {
        spawn(async move {
            match api::list_messages(id).await {
                Ok(list) => messages.set(list),
                Err(err) => error.set(Some(err)),
            }
        });
    };

    rsx! {
        document::Stylesheet { href: asset!("/assets/style.css") }
        div { class: "app",
            if sidebar_open() {
                button { class: "sidebar-backdrop", aria_label: "Close conversations",
                    onclick: move |_| sidebar_open.set(false),
                }
            }
            aside { class: if sidebar_open() { "sidebar open" } else { "sidebar" },
                div { class: "brand",
                    h1 { "Braintrust" }
                    button { class: "icon-btn", aria_label: "Open settings",
                        onclick: move |_| { screen.set(Screen::Settings); sidebar_open.set(false); },
                        "Settings"
                    }
                }
                button { class: "btn primary",
                    onclick: move |_| {
                        spawn(async move {
                            match api::create_conversation().await {
                                Ok(conv) => {
                                    active.set(Some(conv.id));
                                    messages.set(vec![]);
                                    screen.set(Screen::Chat);
                                    sidebar_open.set(false);
                                    refresh_conversations();
                                }
                                Err(err) => error.set(Some(err)),
                            }
                        });
                    },
                    "New conversation"
                }
                input {
                    class: "search",
                    r#type: "search",
                    placeholder: "Search conversations",
                    aria_label: "Search conversations",
                    value: "{query}",
                    oninput: move |e| {
                        query.set(e.value());
                        refresh_conversations();
                    }
                }
                div { class: "conv-list",
                    for conv in conversations() {
                        button {
                            class: if active() == Some(conv.id) { "conv-item active" } else { "conv-item" },
                            onclick: {
                                let id = conv.id;
                                move |_| {
                                    active.set(Some(id));
                                    screen.set(Screen::Chat);
                                    sidebar_open.set(false);
                                    load_messages(id);
                                }
                            },
                            span { "{conv.title}" }
                            if let Some(preview) = conv.preview.clone() {
                                small { "{preview}" }
                            }
                        }
                    }
                }
            }
            section { class: "main",
                header { class: "topbar",
                    div { class: "row",
                        button { class: "icon-btn menu-btn", aria_label: "Open conversations",
                            onclick: move |_| sidebar_open.set(!sidebar_open()),
                            "Menu"
                        }
                        strong {
                            if screen() == Screen::Settings { "Configuration" } else { "Conversation" }
                        }
                    }
                    div { class: "row",
                        if let Some(id) = active() {
                            button { class: "btn",
                                onclick: move |_| {
                                    spawn(async move {
                                        let _ = api::rename_conversation(id, "Renamed conversation").await;
                                        refresh_conversations();
                                    });
                                },
                                "Rename"
                            }
                            button { class: "btn danger",
                                onclick: move |_| {
                                    spawn(async move {
                                        let _ = api::delete_conversation(id).await;
                                        active.set(None);
                                        messages.set(vec![]);
                                        refresh_conversations();
                                    });
                                },
                                "Delete"
                            }
                        }
                        button { class: "btn",
                            onclick: move |_| {
                                let next = if screen() == Screen::Chat { Screen::Settings } else { Screen::Chat };
                                screen.set(next.clone());
                                if next == Screen::Chat {
                                    spawn(async move {
                                        if let Ok(s) = api::load_settings().await {
                                            settings.set(s);
                                        }
                                    });
                                }
                            },
                            if screen() == Screen::Settings { "Back to chat" } else { "Settings" }
                        }
                    }
                }
                if let Some(err) = error() {
                    p { class: "status", style: "padding: 8px 20px; color: var(--danger);", "{err}" }
                }
                if screen() == Screen::Settings {
                    SettingsScreen {}
                } else {
                    div { class: "thread", id: "thread",
                        div { class: "thread-inner",
                            if messages().is_empty() && live_answer().is_empty() {
                                div { class: "card",
                                    if chat_target().is_braintrust() {
                                        h2 { "Ask the swarm" }
                                        p { class: "muted", "Braintrust routes the prompt through planning, roster models, and a synthesis model. You get a clean final answer, with an optional Swarm Trace." }
                                    } else {
                                        h2 { "Ask a single model" }
                                        p { class: "muted", "This conversation talks directly to the selected enrolled model and streams the reply live." }
                                    }
                                }
                            }
                            for msg in messages() {
                                MessageBubble { message: msg }
                            }
                            if !live_answer().is_empty() {
                                article { class: "msg assistant",
                                    div { class: "bubble markdown", dangerous_inner_html: "{render_markdown(&live_answer())}" }
                                    if live_single() {
                                        p { class: "model-chip", "Single model · live" }
                                    }
                                }
                            }
                            if !status().is_empty() {
                                p { class: "status", role: "status", "{status}" }
                            }
                            div { id: "thread-end" }
                        }
                    }
                    div { class: "composer-wrap",
                        form { class: "composer",
                            onsubmit: move |e| {
                                e.prevent_default();
                                let content = draft();
                                if content.trim().is_empty() { return; }
                                let target = chat_target();
                                let existing = active();
                                draft.set(String::new());
                                live_answer.set(String::new());
                                live_single.set(!target.is_braintrust());
                                spawn(async move {
                                    let id = if let Some(id) = existing {
                                        id
                                    } else {
                                        match api::create_conversation().await {
                                            Ok(conv) => {
                                                active.set(Some(conv.id));
                                                conv.id
                                            }
                                            Err(err) => {
                                                error.set(Some(err));
                                                return;
                                            }
                                        }
                                    };
                                    match api::send_message(id, &content, &target).await {
                                        Ok(resp) => {
                                            messages.write().push(resp.user_message);
                                            running.set(Some(resp.run_id));
                                            status.set(if target.is_braintrust() {
                                                "Swarm is working…".into()
                                            } else {
                                                "Model is answering…".into()
                                            });
                                            wait_for_run(resp.run_id, id, messages, status, running, error, live_answer).await;
                                            live_answer.set(String::new());
                                            refresh_conversations();
                                        }
                                        Err(err) => error.set(Some(err)),
                                    }
                                });
                            },
                            div { class: "composer-main",
                                label { class: "sr-only", r#for: "chat-target", "Chat mode" }
                                select {
                                    id: "chat-target",
                                    class: "mode-picker",
                                    aria_label: "Chat mode",
                                    value: "{chat_target_value(&chat_target())}",
                                    onchange: move |e| {
                                        let value = e.value();
                                        if value == "braintrust" {
                                            chat_target.set(ChatTarget::Braintrust);
                                        } else {
                                            chat_target.set(ChatTarget::Model { model: value });
                                        }
                                    },
                                    option { value: "braintrust", "Braintrust" }
                                    for member in settings().roster.iter().filter(|m| m.enabled).cloned() {
                                        option { value: "{member.model}", "{member.display_name}" }
                                    }
                                }
                                textarea {
                                    aria_label: "Message",
                                    placeholder: if chat_target().is_braintrust() { "Message Braintrust" } else { "Message the selected model" },
                                    value: "{draft}",
                                    oninput: move |e| draft.set(e.value()),
                                }
                            }
                            if running().is_some() {
                                button { class: "btn", r#type: "button",
                                    onclick: move |_| {
                                        if let Some(run_id) = running() {
                                            spawn(async move { let _ = api::stop_run(run_id).await; });
                                            running.set(None);
                                            status.set("Stopped".into());
                                        }
                                    },
                                    "Stop"
                                }
                            } else {
                                button { class: "btn primary", r#type: "submit", "Send" }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn chat_target_value(target: &ChatTarget) -> String {
    match target {
        ChatTarget::Braintrust => "braintrust".into(),
        ChatTarget::Model { model } => model.clone(),
    }
}

async fn wait_for_run(
    run_id: Uuid,
    conversation_id: Uuid,
    mut messages: Signal<Vec<Message>>,
    mut status: Signal<String>,
    mut running: Signal<Option<Uuid>>,
    mut error: Signal<Option<String>>,
    mut live_answer: Signal<String>,
) {
    spawn(async move {
        let _ = api::subscribe_run_events(run_id, |event| match event {
            StreamEvent::Status { detail, .. } => status.set(detail),
            StreamEvent::Token { delta, .. } => {
                live_answer.write().push_str(&delta);
            }
            StreamEvent::Error { message, .. } => error.set(Some(message)),
            StreamEvent::Done { .. } | StreamEvent::Trace { .. } => {}
        })
        .await;
    });

    for _ in 0..120 {
        if let Ok(list) = api::list_messages(conversation_id).await {
            let assistant_count = list
                .iter()
                .filter(|m| m.role == MessageRole::Assistant)
                .count();
            let user_count = list.iter().filter(|m| m.role == MessageRole::User).count();
            if assistant_count >= user_count && assistant_count > 0 {
                messages.set(list);
                status.set(String::new());
                running.set(None);
                live_answer.set(String::new());
                scroll_thread_to_end();
                return;
            }
        }
        sleep_ms(250).await;
    }
    running.set(None);
    status.set(String::new());
    error.set(Some("Timed out waiting for the answer".into()));
}

fn scroll_thread_to_end() {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window() {
            if let Some(document) = window.document() {
                if let Some(thread) = document.get_element_by_id("thread") {
                    use wasm_bindgen::JsCast;
                    if let Ok(thread) = thread.dyn_into::<web_sys::HtmlElement>() {
                        thread.set_scroll_top(thread.scroll_height());
                    }
                }
            }
        }
    }
}

async fn sleep_ms(ms: u32) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        tokio::time::sleep(std::time::Duration::from_millis(ms as u64)).await;
    }
    #[cfg(target_arch = "wasm32")]
    {
        gloo_timers::future::TimeoutFuture::new(ms).await;
    }
}

#[component]
fn MessageBubble(message: Message) -> Element {
    let html = render_markdown(&message.content);
    rsx! {
        article { class: if message.role == MessageRole::User { "msg user" } else { "msg assistant" },
            div { class: "bubble markdown", dangerous_inner_html: "{html}" }
            if let Some(trace) = message.swarm_trace.clone() {
                if let Some(model) = trace.single_model.clone().filter(|s| !s.is_empty()) {
                    p { class: "model-chip", "Single model · {model}" }
                } else {
                    details { class: "trace",
                        summary { "Swarm Trace · {trace.mode.as_str()} · {trace.steps.len()} steps" }
                        div { class: "trace-body",
                            p { class: "muted", "{trace.plan.reason}" }
                            p { class: "muted", "Planning · {trace.planning_model} · Synthesis · {trace.synthesis_model}" }
                            for step in trace.steps {
                                div { class: "trace-step",
                                    strong { "{step.kind:?} · {step.model}" }
                                    if let Some(role) = step.role.clone() {
                                        span { class: "muted", " · {role}" }
                                    }
                                    pre { "{step.content}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn render_markdown(src: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TABLES);
    let parser = Parser::new_ext(src, options);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

#[component]
fn SettingsScreen() -> Element {
    let mut settings = use_signal(AppSettings::default);
    let mut keys = use_signal(Vec::<ApiKeyRecord>::new);
    let mut subs = use_signal(Vec::<braintrust_core::SubscriptionRecord>::new);
    let mut key_name = use_signal(|| "OpenRouter".to_string());
    let mut key_secret = use_signal(String::new);
    let mut key_provider = use_signal(|| "openrouter".to_string());
    let mut key_base = use_signal(String::new);
    let mut notice = use_signal(String::new);
    let mut xai_code = use_signal(|| None::<braintrust_core::XaiDeviceStart>);
    let mut paste = use_signal(String::new);

    let reload = move || {
        spawn(async move {
            if let Ok(s) = api::load_settings().await {
                settings.set(s);
            }
            if let Ok(k) = api::list_keys().await {
                keys.set(k);
            }
            if let Ok(s) = api::list_subscriptions().await {
                subs.set(s);
            }
        });
    };

    use_effect(move || reload());

    rsx! {
        div { class: "settings",
            section { class: "card",
                h2 { "Subscriptions" }
                p { class: "muted", "Connect ChatGPT plan usage or SuperGrok / X Premium+. Tokens are stored encrypted on the server." }
                for sub in subs() {
                    div { class: "row",
                        strong {
                            if sub.provider == SubscriptionProvider::OpenAi { "OpenAI · Sign in with ChatGPT" } else { "xAI · SuperGrok / X Premium+" }
                        }
                        span { class: if sub.status == SubscriptionStatus::Connected { "badge ok" } else { "badge" },
                            "{sub.status:?}"
                        }
                        if sub.experimental { span { class: "badge warn", "Experimental client ID" } }
                    }
                }
                div { class: "row",
                    button { class: "btn primary",
                        onclick: move |_| {
                            spawn(async move {
                                match api::openai_start().await {
                                    Ok(start) => {
                                        notice.set(format!("Continue in the browser, then paste the callback URL if needed. Redirect: {}", start.redirect_uri));
                                        open_url(&start.authorize_url);
                                        reload();
                                    }
                                    Err(err) => notice.set(err),
                                }
                            });
                        },
                        "Continue with ChatGPT"
                    }
                    button { class: "btn",
                        onclick: move |_| { spawn(async move { let _ = api::openai_disconnect().await; reload(); }); },
                        "Disconnect OpenAI"
                    }
                }
                label { r#for: "paste", "Paste OpenAI callback URL" }
                input { id: "paste", class: "search", value: "{paste}", oninput: move |e| paste.set(e.value()) }
                button { class: "btn",
                    onclick: move |_| {
                        let url = paste();
                        spawn(async move {
                            match api::openai_paste(&url).await {
                                Ok(()) => { notice.set("OpenAI subscription connected".into()); reload(); }
                                Err(err) => notice.set(err),
                            }
                        });
                    },
                    "Complete OpenAI callback"
                }
                div { class: "row",
                    button { class: "btn primary",
                        onclick: move |_| {
                            spawn(async move {
                                match api::xai_start().await {
                                    Ok(start) => {
                                        notice.set(format!("Open {} and enter code {}", start.verification_uri, start.user_code));
                                        if let Some(url) = start.verification_uri_complete.clone() { open_url(&url); }
                                        xai_code.set(Some(start));
                                    }
                                    Err(err) => notice.set(err),
                                }
                            });
                        },
                        "Connect xAI"
                    }
                    button { class: "btn",
                        onclick: move |_| {
                            spawn(async move {
                                match api::xai_poll().await {
                                    Ok(v) => { notice.set(v.to_string()); reload(); }
                                    Err(err) => notice.set(err),
                                }
                            });
                        },
                        "Poll xAI login"
                    }
                    button { class: "btn",
                        onclick: move |_| { spawn(async move { let _ = api::xai_disconnect().await; reload(); }); },
                        "Disconnect xAI"
                    }
                }
                if let Some(start) = xai_code() {
                    p { "Verification URL: {start.verification_uri}" }
                    p { "User code: {start.user_code}" }
                }
            }
            section { class: "card",
                h2 { "API keys" }
                p { class: "muted", "Add any number of named keys for OpenRouter, OpenAI, xAI, Anthropic, or a custom OpenAI-compatible endpoint." }
                div { class: "field",
                    label { r#for: "key-name", "Name" }
                    input { id: "key-name", value: "{key_name}", oninput: move |e| key_name.set(e.value()) }
                }
                div { class: "field",
                    label { r#for: "key-provider", "Provider" }
                    select { id: "key-provider", value: "{key_provider}", onchange: move |e| key_provider.set(e.value()),
                        option { value: "openrouter", "OpenRouter" }
                        option { value: "openai", "OpenAI" }
                        option { value: "xai", "xAI" }
                        option { value: "anthropic", "Anthropic" }
                        option { value: "custom", "Custom OpenAI-compatible" }
                    }
                }
                div { class: "field",
                    label { r#for: "key-secret", "Secret" }
                    input { id: "key-secret", r#type: "password", value: "{key_secret}", oninput: move |e| key_secret.set(e.value()) }
                }
                div { class: "field",
                    label { r#for: "key-base", "Custom base URL" }
                    input { id: "key-base", value: "{key_base}", oninput: move |e| key_base.set(e.value()) }
                }
                button { class: "btn primary",
                    onclick: move |_| {
                        let req = CreateApiKeyRequest {
                            name: key_name(),
                            provider: ProviderKind::parse(&key_provider()).unwrap_or(ProviderKind::Custom),
                            secret: key_secret(),
                            base_url: {
                                let b = key_base();
                                if b.trim().is_empty() { None } else { Some(b) }
                            },
                        };
                        spawn(async move {
                            match api::create_key(req).await {
                                Ok(_) => { key_secret.set(String::new()); reload(); }
                                Err(err) => notice.set(err),
                            }
                        });
                    },
                    "Add API key"
                }
                for key in keys() {
                    div { class: "row",
                        span { "{key.name} · {key.provider.as_str()}" }
                        span { class: if key.enabled { "badge ok" } else { "badge" }, if key.enabled { "enabled" } else { "disabled" } }
                        button { class: "btn",
                            onclick: {
                                let id = key.id;
                                move |_| { spawn(async move { let _ = api::test_key(id).await; reload(); }); }
                            },
                            "Test"
                        }
                        button { class: "btn",
                            onclick: {
                                let id = key.id;
                                let enabled = key.enabled;
                                move |_| {
                                    spawn(async move {
                                        let _ = api::update_key(id, braintrust_core::UpdateApiKeyRequest {
                                            name: None, secret: None, base_url: None, enabled: Some(!enabled)
                                        }).await;
                                        reload();
                                    });
                                }
                            },
                            if key.enabled { "Disable" } else { "Enable" }
                        }
                        button { class: "btn danger",
                            onclick: {
                                let id = key.id;
                                move |_| { spawn(async move { let _ = api::delete_key(id).await; reload(); }); }
                            },
                            "Delete"
                        }
                    }
                }
            }
            section { class: "card",
                h2 { "Swarm models" }
                p { class: "muted", "The planning model chooses Direct, Collaborate, or Compete. The synthesis model writes the final Collaborate refine and Compete judge answers. Recommended defaults are OpenRouter slugs; any OpenRouter model id works." }
                ModelPickerField {
                    id: "planning-model".to_string(),
                    label: "Planning model".to_string(),
                    value: settings().planning_model.clone(),
                    recommended: RECOMMENDED_PLANNING_MODELS,
                    on_change: move |value: String| {
                        let mut s = settings();
                        s.planning_model = value.clone();
                        s.orchestrator_model = value;
                        settings.set(s);
                    }
                }
                ModelPickerField {
                    id: "synthesis-model".to_string(),
                    label: "Synthesis / summary model".to_string(),
                    value: settings().synthesis_model.clone(),
                    recommended: RECOMMENDED_SYNTHESIS_MODELS,
                    on_change: move |value: String| {
                        let mut s = settings();
                        s.synthesis_model = value;
                        settings.set(s);
                    }
                }
                div { class: "field",
                    label { r#for: "mode", "Default mode" }
                    select { id: "mode",
                        value: "{settings().default_mode.as_str()}",
                        onchange: move |e| {
                            let mut s = settings();
                            s.default_mode = SwarmMode::parse(&e.value()).unwrap_or(SwarmMode::Auto);
                            settings.set(s);
                        },
                        option { value: "auto", "auto" }
                        option { value: "collaborate", "collaborate" }
                        option { value: "compete", "compete" }
                    }
                }
                div { class: "field",
                    label { r#for: "xai-client", "xAI client ID (experimental public Grok CLI default)" }
                    input { id: "xai-client", value: "{settings().xai_client_id}",
                        oninput: move |e| {
                            let mut s = settings();
                            s.xai_client_id = e.value();
                            settings.set(s);
                        }
                    }
                }
                h3 { "Active roster" }
                for (idx, member) in settings().roster.iter().cloned().enumerate() {
                    div { class: "roster-row",
                        div { class: "row",
                            span { "{member.display_name} · {member.model}" }
                            button { class: "btn",
                                onclick: move |_| {
                                    let mut s = settings();
                                    if let Some(m) = s.roster.get_mut(idx) { m.enabled = !m.enabled; }
                                    settings.set(s);
                                },
                                if member.enabled { "Disable" } else { "Enable" }
                            }
                        }
                        label { r#for: "or-slug-{idx}", "OpenRouter slug" }
                        input {
                            id: "or-slug-{idx}",
                            value: "{member.openrouter_model.clone().unwrap_or_default()}",
                            oninput: move |e| {
                                let mut s = settings();
                                if let Some(m) = s.roster.get_mut(idx) {
                                    let value = e.value();
                                    m.openrouter_model = if value.trim().is_empty() { None } else { Some(value) };
                                }
                                settings.set(s);
                            }
                        }
                    }
                }
                div { class: "row",
                    button { class: "btn primary",
                        onclick: move |_| {
                            let s = settings();
                            spawn(async move {
                                match api::save_settings(&s).await {
                                    Ok(saved) => { settings.set(saved); notice.set("Settings saved".into()); }
                                    Err(err) => notice.set(err),
                                }
                            });
                        },
                        "Save swarm settings"
                    }
                    if !notice().is_empty() {
                        span { class: "status", role: "status", "{notice}" }
                    }
                }
            }
        }
    }
}

#[component]
fn ModelPickerField(
    id: String,
    label: String,
    value: String,
    recommended: &'static [(&'static str, &'static str)],
    on_change: EventHandler<String>,
) -> Element {
    let known = recommended.iter().any(|(slug, _)| *slug == value);
    let select_value = if known {
        value.clone()
    } else {
        "custom".into()
    };
    rsx! {
        div { class: "field",
            label { r#for: "{id}", "{label}" }
            select {
                id: "{id}",
                value: "{select_value}",
                onchange: move |e| {
                    let next = e.value();
                    if next != "custom" {
                        on_change.call(next);
                    }
                },
                for (slug, name) in recommended.iter().copied() {
                    option { value: "{slug}", "{name}" }
                }
                option { value: "custom", "Custom OpenRouter model id" }
            }
            label { r#for: "{id}-custom", "Custom model id" }
            input {
                id: "{id}-custom",
                value: "{value}",
                placeholder: "provider/model",
                oninput: move |e| on_change.call(e.value()),
            }
        }
    }
}

fn open_url(url: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window() {
            let _ = window.open_with_url_and_target(url, "_blank");
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = url;
    }
}
