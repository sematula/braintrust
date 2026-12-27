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
                    .if_exists()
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
}
