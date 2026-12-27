use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    fn use_transaction(&self) -> Option<bool> {
        Some(false)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(AppSettings::Table)
                    .add_column(
                        ColumnDef::new(AppSettings::PlanningModel)
                            .string()
                            .not_null()
                            .default(""),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(AppSettings::Table)
                    .add_column(
                        ColumnDef::new(AppSettings::SynthesisModel)
                            .string()
                            .not_null()
                            .default(""),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(SwarmTraces::Table)
                    .add_column(
                        ColumnDef::new(SwarmTraces::PlanningModel)
                            .string()
                            .not_null()
                            .default(""),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(SwarmTraces::Table)
                    .add_column(
                        ColumnDef::new(SwarmTraces::SynthesisModel)
                            .string()
                            .not_null()
                            .default(""),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(SwarmTraces::Table)
                    .add_column(ColumnDef::new(SwarmTraces::SingleModel).string())
                    .to_owned(),
            )
            .await?;
        manager
            .get_connection()
            .execute_unprepared(
                "DELETE FROM app_settings a USING app_settings b \
                 WHERE a.user_id = b.user_id AND (a.updated_at < b.updated_at OR (a.updated_at = b.updated_at AND a.id < b.id))",
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_app_settings_user_id_unique")
                    .table(AppSettings::Table)
                    .col(AppSettings::UserId)
                    .unique()
                    .if_not_exists()
                    .to_owned(),
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name("idx_app_settings_user_id_unique")
                    .table(AppSettings::Table)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(SwarmTraces::Table)
                    .drop_column(SwarmTraces::SingleModel)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(SwarmTraces::Table)
                    .drop_column(SwarmTraces::SynthesisModel)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(SwarmTraces::Table)
                    .drop_column(SwarmTraces::PlanningModel)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(AppSettings::Table)
                    .drop_column(AppSettings::SynthesisModel)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(AppSettings::Table)
                    .drop_column(AppSettings::PlanningModel)
                    .to_owned(),
            )
            .await?;
        Ok(())
    }
}

#[derive(Iden)]
enum AppSettings {
    Table,
    UserId,
    PlanningModel,
    SynthesisModel,
}

#[derive(Iden)]
enum SwarmTraces {
    Table,
    PlanningModel,
    SynthesisModel,
    SingleModel,
}
