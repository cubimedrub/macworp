use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

/// The provider and API key a user stored for the LLM help: one row per user. The key is
/// encrypted (`ciphertext` with `nonce`), never stored in clear; `key_hint` holds its last
/// characters for display. Rows go with the user (cascade).
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("llm_user_providers")
                    .if_not_exists()
                    .col(big_integer("user_id").primary_key())
                    .col(string("kind"))
                    .col(string("model"))
                    .col(binary("nonce"))
                    .col(binary("ciphertext"))
                    .col(string("key_hint"))
                    .col(timestamp_with_time_zone("updated_at").default(Expr::current_timestamp()))
                    .foreign_key(
                        ForeignKey::create()
                            .from("llm_user_providers", "user_id")
                            .to("users", "id")
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table("llm_user_providers").to_owned())
            .await
    }
}
