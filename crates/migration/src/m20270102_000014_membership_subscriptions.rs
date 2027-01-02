//! M6b：为 `memberships` 表追加自助套餐与 Creem 周期订阅元数据列及索引。
//!
//! 全部新增列均可空，对存量 `admin_grant` / `purchase` 会员记录零破坏兼容；
//! 与 `rustineverything-pro` 既有 4 条冻结迁移零命名冲突。

use sea_orm_migration::prelude::*;

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    "m20270102_000014_membership_subscriptions"
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .alter_table(
        Table::alter()
          .table(Memberships::Table)
          .add_column_if_not_exists(ColumnDef::new(Memberships::PlanId).string_len(64))
          .add_column_if_not_exists(ColumnDef::new(Memberships::Provider).string_len(32))
          .add_column_if_not_exists(ColumnDef::new(Memberships::ProviderCustomerId).string_len(128))
          .add_column_if_not_exists(
            ColumnDef::new(Memberships::ProviderSubscriptionId).string_len(128),
          )
          .add_column_if_not_exists(ColumnDef::new(Memberships::SubscriptionStatus).string_len(32))
          .to_owned(),
      )
      .await?;

    manager
      .create_index(
        Index::create()
          .name("idx_memberships_provider_sub")
          .if_not_exists()
          .table(Memberships::Table)
          .col(Memberships::Provider)
          .col(Memberships::ProviderSubscriptionId)
          .to_owned(),
      )
      .await?;

    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .drop_index(
        Index::drop()
          .name("idx_memberships_provider_sub")
          .if_exists()
          .table(Memberships::Table)
          .to_owned(),
      )
      .await?;

    manager
      .alter_table(
        Table::alter()
          .table(Memberships::Table)
          .drop_column(Memberships::SubscriptionStatus)
          .drop_column(Memberships::ProviderSubscriptionId)
          .drop_column(Memberships::ProviderCustomerId)
          .drop_column(Memberships::Provider)
          .drop_column(Memberships::PlanId)
          .to_owned(),
      )
      .await?;

    Ok(())
  }
}

#[derive(DeriveIden)]
enum Memberships {
  Table,
  PlanId,
  Provider,
  ProviderCustomerId,
  ProviderSubscriptionId,
  SubscriptionStatus,
}
