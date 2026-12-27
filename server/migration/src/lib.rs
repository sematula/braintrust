#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;

mod m20261227_000001_braintrust_schema;
mod m20261227_000002_planning_synthesis_models;
mod m20261227_000003_unique_settings_user;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261227_000001_braintrust_schema::Migration),
            Box::new(m20261227_000002_planning_synthesis_models::Migration),
            Box::new(m20261227_000003_unique_settings_user::Migration),
        ]
    }
}
