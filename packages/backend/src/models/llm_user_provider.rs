use sea_orm::{TransactionTrait, entity::prelude::*};

/// The provider and API key a user stored for the LLM help (one row per user).
///
/// The key is only ever stored encrypted: `ciphertext` and `nonce` come from
/// [`crate::llm::KeyCipher`], which binds them to the user and the kind. Rows are deleted with
/// the user (foreign key cascade). `Debug` shows only the encrypted bytes.
#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "llm_user_providers")]
pub struct Model {
    /// The user the row belongs to
    #[sea_orm(primary_key, auto_increment = false)]
    pub user_id: i64,
    /// Name of the [`macworp_core::llm::ProviderKind`] (`openai`, `anthropic`, ...)
    pub kind: String,
    /// Model name
    pub model: String,
    /// Address of the user's own self-hosted server, empty for a hosted provider
    pub base_url: String,
    /// Random nonce of the encryption
    pub nonce: Vec<u8>,
    /// The encrypted API key
    pub ciphertext: Vec<u8>,
    /// Last characters of the key for display, empty for short keys
    pub key_hint: String,
    /// When the row was last written
    pub updated_at: DateTimeUtc,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// The user's stored provider.
    ///
    /// # Arguments
    /// * `db` - database connection
    /// * `user_id` - the user
    pub async fn of_user(db: &DatabaseConnection, user_id: i64) -> Result<Option<Self>, DbErr> {
        Entity::find_by_id(user_id).one(db).await
    }

    /// Stores the user's provider, replacing a previous one.
    ///
    /// # Arguments
    /// * `db` - database connection
    /// * `row` - the complete row to store (key already encrypted)
    pub async fn replace(db: &DatabaseConnection, row: Model) -> Result<(), DbErr> {
        let transaction = db.begin().await?;
        Entity::delete_by_id(row.user_id).exec(&transaction).await?;
        ActiveModel::from(row).insert(&transaction).await?;
        transaction.commit().await
    }

    /// Removes the user's stored provider and key.
    ///
    /// # Arguments
    /// * `db` - database connection
    /// * `user_id` - the user
    ///
    /// # Returns
    /// Whether a row existed.
    pub async fn remove(db: &DatabaseConnection, user_id: i64) -> Result<bool, DbErr> {
        Ok(Entity::delete_by_id(user_id).exec(db).await?.rows_affected > 0)
    }
}
