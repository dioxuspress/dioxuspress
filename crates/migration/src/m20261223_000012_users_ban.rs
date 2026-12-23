//! User ban fields (`users.banned_at`, `users.ban_reason`).
//!
//! Keeps account suspension orthogonal to `users.role` (`admin` / `member` / `guest`):
//! unbanning restores the user's prior role without data loss, while `ban_reason`
//! preserves the moderation note for admins.

use sea_orm_migration::prelude::*;

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    "m20261223_000012_users_ban"
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .alter_table(
        Table::alter()
          .table(Users::Table)
          .add_column_if_not_exists(ColumnDef::new(Users::BannedAt).timestamp_with_time_zone())
          .add_column_if_not_exists(ColumnDef::new(Users::BanReason).string_len(255))
          .to_owned(),
      )
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .alter_table(
        Table::alter()
          .table(Users::Table)
          .drop_column(Users::BanReason)
          .drop_column(Users::BannedAt)
          .to_owned(),
      )
      .await?;
    Ok(())
  }
}

#[derive(DeriveIden)]
enum Users {
  Table,
  BannedAt,
  BanReason,
}
