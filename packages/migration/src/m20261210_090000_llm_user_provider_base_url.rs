use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// The address of a self-hosted server a user named as their own LLM provider (Ollama,
/// llama.cpp or another OpenAI-compatible server). Empty for the hosted providers, whose
/// endpoint is fixed. The API key may now be empty (a server without authentication): it is
/// stored encrypted like any other value.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table("llm_user_providers")
                    .add_column(
                        ColumnDef::new("base_url")
                            .string()
                            .not_null()
                            .default(""),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table("llm_user_providers")
                    .drop_column("base_url")
                    .to_owned(),
            )
            .await
    }
}
