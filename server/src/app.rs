use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{BackgroundWorker, Queue},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    db::truncate_table,
    environment::Environment,
    task::Tasks,
    Result,
};
use migration::Migrator;

use crate::{
    controllers,
    crypto::CredentialCipher,
    models::_entities::{
        api_keys, app_settings, conversations, messages, oauth_pending, subscriptions, swarm_steps,
        swarm_traces, users,
    },
    runtime::RunHub,
    workers::swarm::SwarmWorker,
};

pub struct App;

#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self, Migrator>(mode, environment, config).await
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        let cipher = CredentialCipher::from_env(&ctx.environment)?;
        ctx.shared_store.insert(cipher);
        ctx.shared_store.insert(RunHub::new());
        crate::oauth::spawn_loopback_callback(ctx.clone());
        Ok(ctx)
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes()
            .add_route(controllers::health::routes())
            .add_route(controllers::conversations::routes())
            .add_route(controllers::runs::routes())
            .add_route(controllers::api_keys::routes())
            .add_route(controllers::subscriptions::routes())
            .add_route(controllers::settings::routes())
            .add_route(controllers::subscriptions::loopback_routes())
    }

    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue.register(SwarmWorker::build(ctx)).await?;
        Ok(())
    }

    fn register_tasks(_tasks: &mut Tasks) {}

    async fn seed(_ctx: &AppContext, _base: &std::path::Path) -> Result<()> {
        Ok(())
    }

    async fn truncate(ctx: &AppContext) -> Result<()> {
        truncate_table(&ctx.db, swarm_steps::Entity).await?;
        truncate_table(&ctx.db, swarm_traces::Entity).await?;
        truncate_table(&ctx.db, messages::Entity).await?;
        truncate_table(&ctx.db, conversations::Entity).await?;
        truncate_table(&ctx.db, api_keys::Entity).await?;
        truncate_table(&ctx.db, subscriptions::Entity).await?;
        truncate_table(&ctx.db, oauth_pending::Entity).await?;
        truncate_table(&ctx.db, app_settings::Entity).await?;
        truncate_table(&ctx.db, users::Entity).await?;
        Ok(())
    }
}
