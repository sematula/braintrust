use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    fn use_transaction(&self) -> Option<bool> {
        // Yugabyte YSQL does not run DDL inside a transaction by default.
        Some(false)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Users::Table)
                    .if_not_exists()
                    .col(ColumnDef::new(Users::Id).uuid().not_null().primary_key())
                    .col(ColumnDef::new(Users::Email).string().not_null())
                    .col(ColumnDef::new(Users::Name).string().not_null())
                    .col(
                        ColumnDef::new(Users::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Users::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Conversations::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(Conversations::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(Conversations::UserId).uuid().not_null())
                    .col(ColumnDef::new(Conversations::Title).string().not_null())
                    .col(
                        ColumnDef::new(Conversations::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Conversations::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(Conversations::Table, Conversations::UserId)
                            .to(Users::Table, Users::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Messages::Table)
                    .if_not_exists()
                    .col(ColumnDef::new(Messages::Id).uuid().not_null().primary_key())
                    .col(ColumnDef::new(Messages::ConversationId).uuid().not_null())
                    .col(ColumnDef::new(Messages::Role).string().not_null())
                    .col(ColumnDef::new(Messages::Content).text().not_null())
                    .col(
                        ColumnDef::new(Messages::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(Messages::Table, Messages::ConversationId)
                            .to(Conversations::Table, Conversations::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(SwarmTraces::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(SwarmTraces::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(SwarmTraces::MessageId).uuid().not_null())
                    .col(ColumnDef::new(SwarmTraces::Mode).string().not_null())
                    .col(
                        ColumnDef::new(SwarmTraces::OrchestratorModel)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(SwarmTraces::PlanJson).json().not_null())
                    .col(ColumnDef::new(SwarmTraces::TotalLatencyMs).big_integer())
                    .col(
                        ColumnDef::new(SwarmTraces::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(SwarmTraces::Table, SwarmTraces::MessageId)
                            .to(Messages::Table, Messages::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(SwarmSteps::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(SwarmSteps::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(SwarmSteps::TraceId).uuid().not_null())
                    .col(ColumnDef::new(SwarmSteps::Round).integer().not_null())
                    .col(ColumnDef::new(SwarmSteps::Kind).string().not_null())
                    .col(ColumnDef::new(SwarmSteps::Model).string().not_null())
                    .col(ColumnDef::new(SwarmSteps::Role).string())
                    .col(ColumnDef::new(SwarmSteps::Content).text().not_null())
                    .col(ColumnDef::new(SwarmSteps::LatencyMs).big_integer())
                    .col(ColumnDef::new(SwarmSteps::PromptTokens).integer())
                    .col(ColumnDef::new(SwarmSteps::CompletionTokens).integer())
                    .col(
                        ColumnDef::new(SwarmSteps::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(SwarmSteps::Table, SwarmSteps::TraceId)
                            .to(SwarmTraces::Table, SwarmTraces::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ApiKeys::Table)
                    .if_not_exists()
                    .col(ColumnDef::new(ApiKeys::Id).uuid().not_null().primary_key())
                    .col(ColumnDef::new(ApiKeys::UserId).uuid().not_null())
                    .col(ColumnDef::new(ApiKeys::Name).string().not_null())
                    .col(ColumnDef::new(ApiKeys::Provider).string().not_null())
                    .col(ColumnDef::new(ApiKeys::BaseUrl).string())
                    .col(ColumnDef::new(ApiKeys::SecretCiphertext).text().not_null())
                    .col(ColumnDef::new(ApiKeys::Enabled).boolean().not_null())
                    .col(ColumnDef::new(ApiKeys::LastTestedAt).timestamp_with_time_zone())
                    .col(ColumnDef::new(ApiKeys::LastTestOk).boolean())
                    .col(
                        ColumnDef::new(ApiKeys::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(ApiKeys::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(ApiKeys::Table, ApiKeys::UserId)
                            .to(Users::Table, Users::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Subscriptions::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(Subscriptions::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(Subscriptions::UserId).uuid().not_null())
                    .col(ColumnDef::new(Subscriptions::Provider).string().not_null())
                    .col(ColumnDef::new(Subscriptions::Status).string().not_null())
                    .col(ColumnDef::new(Subscriptions::AccountLabel).string())
                    .col(ColumnDef::new(Subscriptions::TokenCiphertext).text())
                    .col(ColumnDef::new(Subscriptions::MetadataJson).json())
                    .col(
                        ColumnDef::new(Subscriptions::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Subscriptions::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(Subscriptions::Table, Subscriptions::UserId)
                            .to(Users::Table, Users::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(OauthPending::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(OauthPending::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(OauthPending::Provider).string().not_null())
                    .col(ColumnDef::new(OauthPending::State).string().not_null())
                    .col(
                        ColumnDef::new(OauthPending::PayloadCiphertext)
                            .text()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(OauthPending::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(AppSettings::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(AppSettings::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(AppSettings::UserId).uuid().not_null())
                    .col(
                        ColumnDef::new(AppSettings::OrchestratorModel)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(AppSettings::DefaultMode).string().not_null())
                    .col(ColumnDef::new(AppSettings::RosterJson).json().not_null())
                    .col(ColumnDef::new(AppSettings::XaiClientId).string().not_null())
                    .col(ColumnDef::new(AppSettings::HostId).string().not_null())
                    .col(
                        ColumnDef::new(AppSettings::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AppSettings::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(AppSettings::Table, AppSettings::UserId)
                            .to(Users::Table, Users::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(AppSettings::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(OauthPending::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(Subscriptions::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(ApiKeys::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(SwarmSteps::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(SwarmTraces::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(Messages::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(Conversations::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(Users::Table).to_owned())
            .await?;
        Ok(())
    }
}

#[derive(Iden)]
enum Users {
    Table,
    Id,
    Email,
    Name,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden)]
enum Conversations {
    Table,
    Id,
    UserId,
    Title,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden)]
enum Messages {
    Table,
    Id,
    ConversationId,
    Role,
    Content,
    CreatedAt,
}

#[derive(Iden)]
enum SwarmTraces {
    Table,
    Id,
    MessageId,
    Mode,
    OrchestratorModel,
    PlanJson,
    TotalLatencyMs,
    CreatedAt,
}

#[derive(Iden)]
enum SwarmSteps {
    Table,
    Id,
    TraceId,
    Round,
    Kind,
    Model,
    Role,
    Content,
    LatencyMs,
    PromptTokens,
    CompletionTokens,
    CreatedAt,
}

#[derive(Iden)]
enum ApiKeys {
    Table,
    Id,
    UserId,
    Name,
    Provider,
    BaseUrl,
    SecretCiphertext,
    Enabled,
    LastTestedAt,
    LastTestOk,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden)]
enum Subscriptions {
    Table,
    Id,
    UserId,
    Provider,
    Status,
    AccountLabel,
    TokenCiphertext,
    MetadataJson,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden)]
enum OauthPending {
    Table,
    Id,
    Provider,
    State,
    PayloadCiphertext,
    CreatedAt,
}

#[derive(Iden)]
enum AppSettings {
    Table,
    Id,
    UserId,
    OrchestratorModel,
    DefaultMode,
    RosterJson,
    XaiClientId,
    HostId,
    CreatedAt,
    UpdatedAt,
}
