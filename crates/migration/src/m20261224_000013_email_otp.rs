//! Passwordless email OTP verification codes (`email_otp_codes`).
//!
//! Stores only HMAC-SHA256 hashes of 6-digit codes and salted client IP hashes
//! (never plaintext codes or raw IPs), supporting both `"login"` and `"bind"`
//! purposes with atomic single-use consumption and brute-force lockout.

use sea_orm_migration::{prelude::*, schema::*};

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    "m20261224_000013_email_otp"
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .create_table(
        Table::create()
          .table(EmailOtpCodes::Table)
          .if_not_exists()
          .col(big_integer(EmailOtpCodes::Id).not_null().auto_increment().primary_key())
          .col(string_len(EmailOtpCodes::Email, 255).not_null())
          .col(string_len(EmailOtpCodes::Purpose, 16).not_null())
          .col(integer_null(EmailOtpCodes::UserId))
          .col(string_len(EmailOtpCodes::CodeHash, 64).not_null())
          .col(integer(EmailOtpCodes::Attempts).not_null().default(0))
          .col(string_len(EmailOtpCodes::IpHash, 64).not_null())
          .col(
            timestamp_with_time_zone(EmailOtpCodes::CreatedAt)
              .not_null()
              .default(Expr::current_timestamp()),
          )
          .col(timestamp_with_time_zone(EmailOtpCodes::ExpiresAt).not_null())
          .col(timestamp_with_time_zone_null(EmailOtpCodes::ConsumedAt))
          .foreign_key(
            ForeignKey::create()
              .name("fk_email_otp_codes_user")
              .from(EmailOtpCodes::Table, EmailOtpCodes::UserId)
              .to(Users::Table, Users::Id)
              .on_delete(ForeignKeyAction::Cascade),
          )
          .to_owned(),
      )
      .await?;

    manager
      .create_index(
        Index::create()
          .name("idx_email_otp_email_created")
          .table(EmailOtpCodes::Table)
          .col(EmailOtpCodes::Email)
          .col((EmailOtpCodes::CreatedAt, IndexOrder::Desc))
          .if_not_exists()
          .to_owned(),
      )
      .await?;

    manager
      .create_index(
        Index::create()
          .name("idx_email_otp_ip_created")
          .table(EmailOtpCodes::Table)
          .col(EmailOtpCodes::IpHash)
          .col((EmailOtpCodes::CreatedAt, IndexOrder::Desc))
          .if_not_exists()
          .to_owned(),
      )
      .await?;

    manager
      .create_index(
        Index::create()
          .name("idx_email_otp_expires")
          .table(EmailOtpCodes::Table)
          .col(EmailOtpCodes::ExpiresAt)
          .if_not_exists()
          .to_owned(),
      )
      .await?;

    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.drop_table(Table::drop().table(EmailOtpCodes::Table).if_exists().to_owned()).await?;
    Ok(())
  }
}

#[derive(DeriveIden)]
enum EmailOtpCodes {
  Table,
  Id,
  Email,
  Purpose,
  UserId,
  CodeHash,
  Attempts,
  IpHash,
  CreatedAt,
  ExpiresAt,
  ConsumedAt,
}

#[derive(DeriveIden)]
enum Users {
  Table,
  Id,
}
